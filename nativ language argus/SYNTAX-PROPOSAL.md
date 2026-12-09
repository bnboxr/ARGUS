# ARGUS — propunere de sintaxă pentru funcții, ramificații și bucle

Proprietarul alege. Documentul dă trei variante distincte, fiecare în modelul din §2: noduri de valoare cu nume, legate prin `>>`. Nimic din alt limbaj: fără acolade, fără `if`/`for`/`while`/`return`/`def`, fără mnemonice de procesor. `add!` verifică depășirea implicit, ca în seed. `!exit` e efectul de harness (profilul Linux); în raw va fi returnarea din funcția nativă.

Fiecare exemplu e un program complet `[[start]] … [[end]]`, cu un cod de ieșire așteptat. În toate trei: o valoare ajunge într-o ramificație, o buclă reintră, o funcție e apelată, iar efectul e declarat.

---

## Varianta A — regiuni cu porturi tipizate (structură prin cuibărire)

O **regiune** e o bucată de graf cu porturi de intrare și de ieșire. Funcția e o regiune cu un port de rezultat; apelul e `>> nume_regiune`. Ramificația e `fork`, care deschide brațe cuibărite numite; fiecare braț leagă același nume de port, deci acolo se face jonctiunea. Bucla e **reintrarea** în capul regiunii (`>> reenter nume`), permisă doar în poziție finală a unui braț — se compilează în salt la prologul regiunii, fără cadru nou. Efectele se declară pe fiecare regiune, în antet, după semnătură.

```argus
[[start]]
[[effects io]]
[[region bump : (n:u64) -> (m:u64) !none]]
  n, 1:u64 >> add! >> m
[[end]]
[[region climb : (k:u64) -> (out:u64) !none]]
  k, 9:u64 >> lt >> under
  under >> fork >> more, done
  [[more]]
    k >> bump >> k2
    k2 >> reenter climb
  [[end]]
  [[done]]
    k >> out
  [[end]]
[[end]]
0:u64 >> climb >> total
total, 9:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
```

Ieșire: `climb` numără 0→9 prin reintrare, `total` = 9, `eq` dă true, `status` dă 0. Efectul: `[[effects io]]` pe graf, `!none` pe fiecare regiune; un apel poate cere doar efecte conținute în ale apelantului, iar `!exit` consumă `io` din rândul grafului.

---

## Varianta B — graf plat de noduri numite, cu salturi

Fără cuibărire. Un program e o listă plată de noduri; o linie care începe cu `nume >>` **definește** nodul cu acel nume, iar numele e ținta unui salt. Ramificația e `gate`: ia un bool și numește două noduri succesoare (referințe înainte, rezolvate de compilator). Bucla e `>> back nume`: valoarea devine noua legare a nodului țintă și controlul sare acolo — o muchie înapoi, nu un apel. Funcția e o `shape` declarată separat și aplicată prin `>> nume_shape operand`. Efectele se scriu pe nodul care le folosește, între paranteze drepte, iar graful declară rândul admis.

```argus
[[start]]
[[effects io]]
shape bump (n:u64) -> (m:u64)
  n, 1:u64 >> add! >> m
[[end]]
k :: 0:u64
k, 9:u64 >> lt >> under
under >> gate >> step, halt
step >> bump k >> k2
k2 >> back k
halt >> k, 9:u64 >> eq >> ok
ok >> status >> code
code >> !exit [io]
[[end]]
```

Ieșire: 0. Efectul: `[[effects io]]` pe graf, `[io]` pe nodul `!exit`; uniunea efectelor nodurilor trebuie să fie inclusă în rândul grafului.

---

## Varianta C — date în loc de control: șiruri, țesere, despicare și întâlnire

Nu există muchii înapoi deloc. Iterația e o **țesere** (`weave`) a unei forme peste un șir produs de `sweep` dintr-un interval; forma e reintrată o dată per element, cu acumulatorul ca port. Ramificația e `split`, care despică o valoare bool în două brațe numite, iar brațele se unesc la `meet`, care cere ca ambele să producă același tip. Funcția e o `shape`, chemată fie de `weave`, fie direct prin `>> nume_shape`. Efectele fac parte din semnătura formei, după `|`.

```argus
[[start]]
[[effects io]]
[[shape step : (carry:u64, item:u64) -> (next:u64) | none]]
  carry, item >> add! >> next
[[end]]
1:u64 ~ 9:u64 >> sweep >> ticks
ticks, 0:u64 >> weave step >> total
total, 4:u64 >> over >> high
high >> split >> above, below
above >> total, 1:u64 >> step >> a
below >> total, 2:u64 >> step >> b
a, b >> meet >> picked
picked, 46:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
```

Ieșire: 0 (`weave` dă 45, brațul `above` dă 46). Efectul: `| none` pe formă, `[[effects io]]` pe graf, `!exit` acoperit de rând.

---

## Ce costă fiecare în compilator

**A — regiuni.** Parser: blocuri cuibărite (`[[end]]` potrivit pe stivă), antet cu porturi tipizate, brațe. Verificator: fiecare regiune e un șablon de graf — fie se verifică polimorf, fie se monomorfizează; ambele brațe ale unui `fork` trebuie să lege același port cu același tip; `reenter` trebuie să fie ultima operație a brațului (verificare de poziție finală); rânduri de efecte pe regiune cu incluziune la fiecare apel; detecția recursiei neterminale. Generator: convenție de apel proprie și cadre de stivă (obligatoriu, pentru că regiunile sunt funcții), `reenter` ca salt la prolog cu argumente noi, `fork` ca salt condiționat, iar locul de stivă al unui nume legat în ambele brațe trebuie să fie același. Cel mai scump din trei, dar singurul care dă bucle nemărginite și control structurat fără salturi libere — ce trebuie pentru kernel.

**B — graf plat.** Parser: cel mai ieftin; listă plată, fără cuibărire. Verificator: are nevoie de o rezolvare de nume cu referințe înainte și de un graf de control din nume; tipul țintei unui `back` trebuie să coincidă cu tipul valorii împinse; noduri inaccesibile semnalate. Funcțiile sunt mici și separate (parametri, un rezultat, fără cuibărire), efectele se verifică într-un singur loc. Generator: o muchie înapoi e un salt real, iar valoarea trăiește peste saltul înapoi — deci un slot de stivă per nod numit, fără SSA și fără phi la început; cadre doar pentru forme. Mediu. Riscul nu e munca, ci libertatea: `back` permite flux ireductibil, deci va trebui restrâns mai târziu.

**C — date.** Parser: ieftin-mediu (operator nou `~`, intrări de braț după `split`, forme). Verificator: cel mai scump la tipuri — `split` dă două nume cu tipuri care pot diferi, deci `meet` cere unificare și un tip comun; `weave` cere potrivirea semnăturii formei cu (acumulator, element) → acumulator, inclusiv unificarea acumulatorului cu sămânța și cu rezultatul. Nu are nevoie de graf de control, de muchii înapoi sau de apel în poziție finală. Generator: `weave` se reduce la o buclă numărată peste un interval mărginit (simplu), `split`/`meet` la un salt condiționat cu ambele brațe scriind în același slot; formele cer tot convenție de apel. Riscul de creștere: `sweep` e mărginit, deci o buclă „până la condiție" cere o a doua construcție adăugată mai târziu.

**Recomandarea mea: A.** Ține suprafața din §2 neschimbată, dă bucle nemărginite fără o construcție separată (reintrarea e bucla), ține efectele lizibile per regiune și nu deschide ușa salturilor libere, pe care un kernel nu vrea să le moștenească. B e varianta de luat dacă viteza de implementare pentru Etapa 3 primează. C e cea mai frumoasă de citit, dar nu poate exprima o buclă nemărginită fără o extensie ulterioară.
