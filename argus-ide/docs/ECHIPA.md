# Masa echipei ARGUS

Apasă **Echipă**, lângă Chat, sau pornește direct în birou. Pentru a vedea interfața fără transferuri de modele rulează `./ARGUS --agenti 6 --eco --fara-model .` în directorul proiectului extras. Pentru lucru cu selecție automată rulează `./ARGUS --echipa .`. Opțiunea `--eco` limitează generarea la un singur agent simultan.

![Biroul nativ din executabil, cu șase fișiere alocate și echipa oprită](../media/Echipa.png)

## Cum te deplasezi în jurul mesei

Trage un agent sau o zonă liberă. Poți descrie un arc sau trage spre stânga ori dreapta. La eliberare, postul cel mai apropiat de marginea din față se aliniază cu centrul. Un gest mic sub patru pixeli se comportă ca un click. Cu mișcarea redusă, alinierea este imediată. Roata și săgețile stânga/dreapta schimbă agentul. Enter sau **Apropie** arată un singur post. În prim-plan, trage orizontal pentru a trece la alt coleg. **Ansamblu** readuce toată masa.

Apasă **n / 24 agenți** ori folosește **Surse comune → Alege numărul de agenți**. Numărul este totalul dorit. Opțiunea `--agenti N` face aceeași alocare la lansare. Se păstrează sarcinile existente și se aleg mai întâi fișierele deschise și salvate, apoi alte surse eligibile. Dacă lipsesc fișiere, cererea este refuzată înainte să se adauge posturi. Pentru a micșora echipa, revocă explicit posturile vizate sau pornește un plan nou.

## Prima sarcină

1. Salvează documentele. La deschiderea unui plan gol, IDE-ul preia cel mult opt documente eligibile, în ordinea filelor. Alegerea unei file nu pornește modelul. Folosește **+ Agent** ca să alegi o altă cale relativă din proiect sau numele unui fișier nou.
2. Scrie obiectivul comun în **Editează**. Poți porni de la un ID deschis în **Registru**. Folosește **Țintă proprie** pentru cerința fiecărui agent. Alege **Dependență** dacă rezultatul cere munca unui coleg anterior. Ordinea previne cicluri.
3. Dacă vrei referințe din alte fișiere, alege **Surse comune** după stabilirea țintei. Vezi [cum se verifică versiunile](CONTEXT.md). Pornește **Start echipă** cu un GGUF local activ. Alege drepturile pentru acel plan. Generarea și verificarea rulează în fundal în timpul sesiunii. Te poți întoarce la editor cu Esc.
4. Apasă **Skilluri** ca să vezi sau să schimbi metodele de lucru ale agentului selectat. Fiecare agent pornește cu skilluri potrivite fișierului său. Vezi [ghidul skillurilor](SKILLURI.md).
5. Folosește **Mesaj lui A…** sau **Mesaj tuturor**. O schimbare a țintei sau un mesaj recalculează pașii afectați. Se anulează operațiile vechi și se ignoră răspunsurile întârziate. Reviziile existente se păstrează până la revocare ori înlocuire. Un agent suspendat trebuie reluat.
6. După încheiere, deschide **Compară lotul**. Inspectează diferențele și rapoartele. Numai aprobarea ta aplică lotul. La două modificări pe aceeași cale, decide ce propunere păstrezi și revocă cealaltă. Schimbarea fișierelor sau a dovezilor după verificare blochează aprobarea unui lot testat.

## Ce arată scena

| Element | Ce înseamnă |
|---|---|
| Robot și monitor | Click pentru detalii. **Apropie** mărește postul selectat. **Ansamblu** restabilește camera. |
| Eticheta de sub birou | Click pentru deschiderea fișierului. Pentru o cale nouă cu revizie, se deschide propunerea. |
| Ecran | Arată până la șase linii ale paginii curente, ultima editare, textul din editor sau ținta. Contorul arată generarea. Verificarea are indicator separat. |
| Privire și mâini | Mișcarea privirii indică pregătirea contextului. Mâinile se mișcă după apariția primilor tokeni. Mișcarea reprezintă starea agentului. Ea nu măsoară fiecare tastă sau fiecare linie acceptată. |
| Trasee între birouri | O dependență are legătură fixă. Un impuls semnalează trimiterea contextului colegilor sau un mesaj adresat. Istoricul distinge cele două evenimente. |
| Hartă și Listă | Harta afișează simultan traseele pentru planul întreg. Lista arată țintele, starea, dependențele și pașii. Toate posturile sunt așezate în jurul aceleiași mese. Pentru scrisul mic, mărește postul selectat. |
| Diagnostic și Jurnal | Diagnostic descrie agentul, observațiile, dovezile și limitele. Jurnal afișează și schimburile anterioare. Planul păstrează ultimele 400 de evenimente. |

La lansarea unui pas, agentul primește un instantaneu al colegilor. Acesta conține fișierul, ținta, pasul, starea, nota și amprenta disponibile. O dependență directă poate furniza încă 2.000 de caractere. Agentul poate adresa un mesaj tehnic prin câmpul `signal` al răspunsului. Se păstrează ultimele șase mesaje primite per agent. Acestea intră în următoarea cerere a destinatarului, separat de instrucțiunile proprietarului. Un mesaj între colegi nu acordă drepturi, nu rulează comenzi și nu repornește un agent terminat. Mesajele direcționate apar și în jurnal.

## Ce apare în timp real

Monitorul curbat primește date din execuția postului său. În pregătire se vede un fragment inițial. La citire apare începutul paginii trimise agentului. Când răspunsul JSON începe cu `action` egal cu `patch` și ajunge la câmpul `new`, monitorul urmărește ultimele linii decodabile. Panoul din dreapta afișează o zonă mai mare. Un răspuns fără o modificare eligibilă păstrează pagina și contorul. Un pas foarte scurt se poate termina înainte de primul cadru cu ciornă.

Fluxul actualizează previzualizarea cel mult o dată la 70 ms. Sunt reținute până la 1.800 de caractere din finalul înlocuirii. Secțiunile de raționament, câmpul vechi și mesajele între agenți nu sunt afișate ca text de înlocuire. O ciornă neverificată poate fi respinsă sau rescrisă. **Compară lotul** prezintă modificările finale pentru aprobare.

## Limite și reluare

- Planul are cel mult 24 de posturi, inclusiv cele revocate. Numărul de generări simultane este 1–3, în funcție de CPU, RAM și profil. Ponderile sunt partajate în memorie. Fiecare generare concurentă are propriul context de inferență și semnal de anulare. Pașii eliberează contextele pentru reutilizare.
- Agenții eligibili pornesc de la pasul minim. Unul mai rapid așteaptă restul după un pas acceptat. Dependențele neterminate și agenții suspendați au tratament separat. Numărul de pași nu măsoară procentul din proiect.
- Fiecare post lucrează pe un fișier text UTF-8 eligibil de maximum 5.000.000 de octeți, cu pagini de până la 8.500 de octeți. Proiectele de 100 GB și editarea binară arbitrară nu sunt acoperite. Pentru volume mari, împarte sarcinile pe module.
- În lipsa resurselor, la conflict, după trei erori succesive sau la depășirea timpului unui pas, verifică **Diagnostic**. Limita pe pas este de 30 de minute, cu anulare cooperativă. Trei verificări eșuate opresc corecția automată. O pauză nu întrerupe instantaneu un apel nativ în blocaj.
- După închidere se păstrează `team.json` și reviziile din `team/<plan>/A<n>/<amprentă>` sub directorul local al proiectului. La relansare, revizuiește starea și apasă **Start echipă**. Se reia de la ultima revizie salvată. Nu se păstrează tokenii unei generări neterminate. **Plan nou** arhivează metadatele planului precedent în directorul său.
- Starea include cod, propuneri și conversații locale. Evită introducerea secretelor în mesaje. Filtrele de fișiere și conținut sunt euristice. Distribuie numai fișierele pe care vrei să le faci publice.

## Verificarea fiecărui candidat

**Doar propuneri** permite revizuirea fără teste. **Analiză nativă** folosește sintaxa formatelor acceptate și regulile declarative din `argus.tests.json`. Verificatorul citește regulile dinaintea aplicării modificărilor. Agenții nu au dreptul să le editeze prin plan. Un exemplu pentru o funcție de test este

```json
[{"path":"src/lib.rs","contains":["pub fn suma("],"excludes":["todo!()"]}]
```

Câmpul opțional `exact` compară fișierul întreg. Regulile de text nu validează comportamentul la execuție. Pentru proiecte Rust de încredere, opțiunea Cargo încearcă `check` și `test` în copii izolate. Sunt necesare Cargo, fișierele de proiect, dependențele locale și suportul Linux pentru izolarea cerută. Dacă izolarea e indisponibilă, operația este refuzată.

Se verifică pe rând fiecare candidat cu dependențele sale și apoi lotul comun. La eșec, agentul primește raportul pentru corecție. Dovezile din `team/<plan>/checks/<id>/` includ `receipt.json` și `cargo.log`. Copia temporară de lucru este eliminată. Un rezultat de analiză nativă nu constituie o rulare Cargo.

