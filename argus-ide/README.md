# ARGUS IDE · Linux x86_64

26 decembrie 2026 · 9.4.0 · editor în Rust și C/C++ · interfață X11 · AI, voce și agenți pe calculatorul tău

ARGUS merge singur. Nu cere cont, cloud sau alt program. Internetul este folosit numai pentru descărcarea modelului și a recunoașterii vocale la prima pornire și pentru ce ceri tu explicit.

## Începe aici

1. Despachetează arhiva și deschide un terminal în directorul `ARGUS_Nativ`.
2. Verifică pachetul cu `./ARGUS --verifica`.
3. Pornește cu `./ARGUS .` sau pune-l în meniul de aplicații cu `./ARGUS --instaleaza`.

La prima pornire, ARGUS măsoară calculatorul și descarcă modelul potrivit. Pentru un calculator modest folosește `./ARGUS --eco .`.

[Stadiul complet](HANDOFF.md) · [Verificări făcute](docs/DIAGNOSTIC.md) · [Voce](docs/VOCE.md) · [Echipă](docs/ECHIPA.md) · [Skilluri](docs/SKILLURI.md) · [Forge](docs/FORGE.md)

## Ce este nou în 9.4

Toate comenzile se găsesc cu `Ctrl+Shift+P`.

| Caută | Ce face |
|---|---|
| Memorie | ARGUS ține minte deciziile și preferințele tale pentru proiect. Le vezi, le corectezi și le ștergi. |
| Agent critic | Un agent separat caută greșeli în modificările celorlalți înainte să le vezi. |
| Fă planul singur | Scrii un obiectiv, iar ARGUS îl împarte pe agenți și fișiere. |
| Peste noapte | Lucrează la obiectivele tale cât lipsești. Dimineața ai un raport și modificări de aprobat. Nimic nu se scrie fără tine. |
| Hartă de impact | Vezi ce atinge o schimbare de nume înainte să o faci. |
| Previzualizare live | Pagina, fișierul Markdown sau programul tău se actualizează când editezi sau salvezi. |
| „Hey ARGUS” | Pornești conversația prin voce și îl poți întrerupe vorbind peste el. |
| Voce naturală | Zece voci locale. Alegi cu „Alege vocea ARGUS”. |
| Agent | Lucrează în mai mulți pași și îți cere o singură aprobare la final. |
| Servere MCP | Unelte externe, locale sau la o adresă HTTPS. Sunt folosite numai după ce aprobi comanda sau adresa exactă. |
| Securitate | Caută secrete uitate, cod riscant și dependențe cu probleme cunoscute. |
| Siguranță | Oprire de urgență pentru tot ce rulează. |
| Stare | Verifică fiecare parte din ARGUS și arată întâi problemele. |
| Progres | Spune ce s-a îmbunătățit și ce merită făcut. |
| Git · server | Aduce și trimite modificări. Vezi exact ce pleacă înainte de trimitere. |
| Același fișier în două locuri | Două vederi ale aceluiași document. |
| Forge · învață modelul | Modelul de chat învață din exemplele tale, pe procesor. |

### Pornire fără internet

Pune fișierele într-un director `resurse` lângă `ARGUS`. Sunt folosite în locul descărcării, după verificarea amprentei. Pachetul complet are deja acolo vocea naturală. Modelele au numele din tabelul de mai jos. La instalare se copiază și ele.

## Masa echipei

Apasă **Echipă** lângă chat. Pe un plan gol, pornește direct cu `./ARGUS --agenti 6 --eco --fara-model .`. Apasă numărul de agenți pentru a adăuga posturi. Trage de un robot sau de masă ca să rotești toate posturile. Apasă **Apropie** sau Enter pentru detalii. Un click pe eticheta fișierului te duce în editor.

Scrie ținta, alege **Surse comune** dacă vrei să atașezi fragmente din proiect și pornește cu **Start echipă** după încărcarea unui GGUF. Monitoarele afișează starea și pagina curentă. La generarea unei modificări, textul nou devine vizibil înainte de aprobare. Fișierele se schimbă la acceptarea lotului.

[Echipă](docs/ECHIPA.md) · [Skillurile agenților](docs/SKILLURI.md) · [Căutare și context](docs/CONTEXT.md) · [Extensii native](docs/EXTENSII.md) · [Randare](docs/COMPONENTE.md) · [Forge CPU](docs/FORGE.md)

![Captură nativă a biroului, înainte de pornire](media/Echipa.png)

## Pornire

| Scop | Comandă |
|---|---|
| Deschide IDE-ul pe propriile surse | `./ARGUS .` |
| Deschide biroul înainte de încărcarea unui model | `./ARGUS --echipa --fara-model .` |
| Deschide alt proiect | `./ARGUS /cale/spre/proiect` |
| Pune ARGUS în meniul de aplicații | `./ARGUS --instaleaza` |
| Scoate ARGUS. Proiectele rămân. | `./ARGUS --dezinstaleaza` |
| Revino la versiunea instalată înainte | `./ARGUS --versiunea-anterioara` |
| Omite pornirea automată a modelului | `./ARGUS --fara-model .` |
| Folosește desenarea prin Cairo | `./ARGUS --cpu --fara-model .` |
| Deschide emblema animată | `./ARGUS --sigla --fara-model .` |

Dacă programul de dezarhivare a pierdut dreptul de execuție, aplică `chmod +x ARGUS`. Verificarea compară fișierele enumerate în `SHA256SUMS` cu amprentele incluse în pachet. După editarea lor, diferențele sunt normale. Fișierele adăugate ulterior nu sunt verificate.

## Resurse și alegerea modelului

Poți înlocui punctul cu directorul proiectului tău. Pentru a edita fără pornirea AI folosește `./ARGUS --eco --fara-model .`.

| Comandă | Rezultat |
|---|---|
| `./ARGUS .` | Editorul se deschide imediat. După circa 8 secunde pornește selecția automată, dacă este activată în preferințe. |
| `./ARGUS --eco .` | Păstrează profilul economic în această sesiune și permite selecția AI. |
| `./ARGUS --resurse` | Citește RAM, CPU și disc. Afișează o estimare fără sondă de viteză, rețea sau model. |
| `./ARGUS --bench` | Măsoară CPU și citirea din memorie, apoi calculează planul în terminal. Nu deschide fereastra, nu modifică registrul și nu descarcă un model. |
| `./ARGUS --monitor .` | Măsoară resursele timp de o secundă și scrie datele în JSON. Nu deschide fereastra. |
| `./ARGUS --panou-resurse --fara-model .` | Deschide IDE-ul pe panoul Monitor. |
| `./ARGUS --intreaba "întrebare" .` | Răspunde în terminal, fără fereastră. |
| `./ARGUS --noapte "obiectiv" --ore 6 --verifica-cargo .` | Lucrează fără fereastră. Modificările așteaptă aprobarea ta. |
| `./ARGUS --evalueaza inclus .` | Măsoară ce știe modelul ales, pe 31 de întrebări. |
| `./ARGUS --securitate .` | Verifică proiectul. Se încheie cu eroare dacă găsește probleme grave. |
| `./ARGUS --inventar .` | Scrie lista bibliotecilor folosite, în format CycloneDX. |
| `./ARGUS --prompt` | Scrie la ieșirea standard promptul master încorporat, exact cum a fost furnizat. |

### Cum alege ARGUS modelul

O măsurătoare scurtă pe CPU rulează pe firul asistentului. Sunt luate în calcul numărul de procesoare logice disponibile, limitele de memorie Linux, memoria disponibilă în acel moment, fișierele parțiale și spațiul liber pe volumul modelelor. Sonda măsoară operații cu întregi. Viteza de generare devine disponibilă numai după o inferență reală.

| Variantă GGUF | Fișier | RAM disponibilă estimată pentru admitere | Procesoare logice | Prag orientativ al sondei |
|---|---:|---:|---:|---:|
| Qwen3 0,6B Q4_K_M | 397 MB | 2.343 MiB | 1+ | fără prag |
| Qwen3 1,7B Q4_K_M | 1,11 GB | 4.141 MiB | 3+ | 350 milioane de perechi/s |
| Qwen3 4B Q4_K_M | 2,50 GB | 6.146 MiB | 6+ | 900 milioane de perechi/s |

La selecția automată, ARGUS alocă temporar 32 MiB pentru trei citiri. Folosește mediana în MiB/s și un buget de jumătate de secundă de citire. Astfel, dacă o variantă de 1,7B sau 4B depășește bugetul, algoritmul încearcă o variantă mai mică. Varianta de 0,6B trebuie să respecte în continuare limitele de RAM și disc. Valorile de citire pot include efectul memoriei cache a procesorului. Ele nu oferă o garanție de viteză a inferenței.

Pragurile sunt estimări rotunjite, exprimate în memorie disponibilă, după ce sistemul și programele deschise și-au luat partea. Bugetul include fișierul modelului, 704 MiB de rezervă și o estimare de cache pentru 40.960 de tokeni. Se cere și o marjă de 384 MiB pe disc când mai trebuie descărcați octeți. Pentru o cerere reală, motorul recalculează contextul și memoria. La Qwen3 poate folosi un cache la 8 sau 4 biți dacă varianta la 16 biți nu încape. Precizia redusă poate modifica răspunsul. Modelul de 0,6B are capacitate limitată pentru sarcini complexe.

Când nu încape nicio variantă, poți continua editarea. În panoul Modele alegi „Măsoară resursele” pentru diagnostic sau „Alege automat după resurse” pentru o selecție nouă cu posibilitate de descărcare. Un model ales manual rămâne preferat între porniri. Pentru modul automat se reevaluează resursele la pornire. Planul se păstrează în `models/hardware-model-plan.json` sub directorul de stare.

Cele trei fișiere sunt fixate la revizii și amprente în `src/assistant.rs`. Pentru 0,6B este folosită cuantizarea Unsloth Q4_K_M din depozitul Hugging Face. Pentru 1,7B și 4B sunt păstrate variantele comunitare Huihui din configurația inițială. Niciuna dintre greutăți nu face parte din arhivă. Dacă prima sursă nu răspunde, modelele de 0,6B și 4B se iau dintr-o a doua sursă publică, cu amprente proprii. Descărcarea folosește HTTPS și încearcă reluarea cu Range. Sunt permise două reîncercări pentru erori tranzitorii. Verificarea antetului, lungimii și SHA-256 precedă instalarea. Un fișier nevalid este păstrat separat. O copie nevalidă poate ocupa spațiu până la curățarea explicită.

### Fluiditate și măsurători

Pe un sistem cu cel mult două procesoare logice sau cu mai puțin de 5 GiB disponibili, interfața pornește direct în profilul economic. Poate trece în acest profil și după patru cadre consecutive de cel puțin 36 ms. Tastarea și clicurile cer redesenare imediată. Mișcările repetate ale mouse-ului se grupează. Exploratorul refolosește lista până la schimbarea arborelui, iar chatul pregătește mesajele vizibile începând de la final. Sesiunea păstrează istoricul. Aceste măsuri nu garantează un anumit număr de cadre pe secundă.

În `Ctrl+Shift+P` caută „Profil economic”, „Timpi de răspuns”, „Performanță” sau „limite p95”. Sunt disponibile până la 1.024 de măsurători detaliate pentru generările reușite. TTFT este timpul până la primul token. p50 este mediana calculată prin rang, iar p95 este valoarea de la rangul 95%. RSS reprezintă memoria rezidentă a procesului la final. Timpul CPU include activitatea întregului proces. Lipsa unui tarif este vizibilă în raport, fără o valoare inventată.

Pentru comparația între modele se salvează anterior un plan cu amprentele, configurația, ordinea cazurilor și pragurile. Cache-ul se resetează la începutul fiecărei serii. Limitele opționale se scriu ca două numere în milisecunde, pentru primul token și durata totală. `0 0` le dezactivează. Promovarea cere o comparație eligibilă și o decizie manuală.

În profil economic, procesele Cargo pornite din IDE primesc limita de o sarcină paralelă. Aceeași limită este transmisă constructorului C/C++ din proiect, testelor Rust și bibliotecii Rayon. În profil normal limita transmisă este de cel mult trei sarcini. Aceste setări sunt recomandări pentru uneltele care citesc variabilele respective. Selecția automată a modelului așteaptă încheierea unei compilări deja pornite.

Dacă vrei să păstrezi RAM pentru compilare, alege „Modele” → „Eliberează RAM” după ce se termină răspunsul. Comanda descarcă din memorie motorul modelului și cache-ul conversației. GGUF-ul rămâne pe disc și istoricul rămâne în sesiune. „Reîncarcă local” verifică modelul înregistrat și îl încarcă fără cerere de rețea. Este disponibil și când ai pornit cu `--fara-model`.

### Recuperarea lucrului

La salvarea stării se actualizează o copie automată pe intervale de cinci minute, în patru poziții rotative. Sunt incluse conversațiile, configurația proiectului și ciornele nesalvate. `Ctrl+Shift+P` → „Recuperare · salvează punct manual” actualizează separat copia `manual`. Copia suplimentară are limita de 128 MiB. Directorul de stare conține date private ale proiectului.

1. Cu editorul închis, listează copiile pentru proiect folosind `./ARGUS /cale/proiect --lista-copii`.
2. Alege un identificator valid din listă. Pentru copia manuală folosește `./ARGUS /cale/proiect --recupereaza manual`.
3. Pornește din nou IDE-ul. Verifică diferențele față de fișierele modificate pe disc înainte de salvare.

Restaurarea verifică amprenta, păstrează vechea stare în `inainte-…` și poate continua la repornire dacă a fost întreruptă. Nu rescrie sursele proiectului. Pentru a evita două sesiuni care scriu aceeași stare se acceptă un singur proces ARGUS interactiv pe director de proiect. Copiile locale nu protejează împotriva pierderii discului. Păstrează proiectul și directorul de stare pe un mediu separat când vrei să le muți.

### Comenzi în editor

| Caută în paleta de comenzi | Ce poți face |
|---|---|
| Arhitectură | Generezi `ARGUS-Arhitectura.md` din fișierele salvate în `src/`, notele de decizie și registrul de riscuri. Compari apoi raportul cu starea curentă. |
| CI · verifică GitHub Actions | Primești ordinea joburilor, ciclurile, referințele lipsă și pașii incorecți în `ARGUS-CI.md`. Analiza nu pornește vreun job. |
| Inventar și audit | Alegi responsabilul și previzualizezi `ARGUS-Dependente.md` pentru Cargo. Verificarea acoperă sursele și formatul amprentelor declarate. |
| Fișe reutilizabile | Selectezi o fișă din `.argus/skills`. În ciornă apar calea, versiunea și amprenta. Citești conținutul înainte de trimitere. |
| Raport local de panică | Alegi dacă se salvează local ultimul eveniment Rust. Opțiunea este oprită inițial. Conține numai timpul, versiunea, tipul și linia. |
| Previzualizare | În imagini și PDF, `+` și `-` schimbă mărirea, iar `0` revine la încadrare. Folosești săgețile pentru deplasare și Page Up sau Page Down pentru pagini. În notebook se afișează codul și rezultatele text salvate. |

Pentru un exemplu de analiză CI folosește proiectul dezarhivat. Comanda CI de analiză citește `.github/workflows/argus.yml`. Configurația are un job Linux declanșat manual. Raportul permite verificarea pașilor înainte de orice publicare. Fluxul separat din GitHub Actions este opțional și trebuie lansat explicit. Niciun serviciu CI nu este necesar ca să deschizi editorul.

### Interfață monocromă și model la pornire

În `Ctrl+Shift+P` caută „Lumină albă”. „Discretă” este setarea inițială, cu unde fine și reflexii pe margini. „Contur” păstrează reflexiile și elimină undele. „Fluidă” accentuează undele. Alegerea se păstrează per proiect. Atât interfața GLX, cât și varianta CPU sunt desenate nativ. Litera A din particule răspunde la energia semnalului vocal, iar replicile rămân în chat. Punctele de oprire simple și condiționate au marcaje distincte lângă numărul liniei.

`./ARGUS . --model /cale/model.gguf` deschide un fișier local ales de tine, fără selecția automată din acea pornire. Modelul activ rămâne în registru la încărcarea reușită. În „Ieșire” vezi dimensiunea cererii minime tokenizate cu promptul complet și contextul de antrenare declarat. `--model` și `--fara-model` se exclud. Nu se includ greutăți în arhivă.

Film demonstrativ de 12,5 secunde, 375 de cadre la 30 fps. Folosește replici sintetice în engleză și cadre produse de aplicație. În utilizarea interactivă, emblema se desenează din cod la fiecare cadru. Clipul nu se redă în IDE.

## Promptul tău se încarcă automat

Promptul tău original este în program, neschimbat. Implicit, fiecare cerere primește părțile lui care țin de sarcină, ca răspunsul să vină mai repede. Pentru promptul întreg la fiecare cerere, alege „Prompt ARGUS · adaptat sau integral”. Un model mic are nevoie de mult timp pentru textul întreg.

Partea comună rămâne în memoria modelului și pe disc, așa că următoarea pornire este mai rapidă. Preferințele personale și memoria proiectului se adaugă separat. Dacă fereastra modelului este prea mică, vezi o eroare. Textul nu se scurtează pe ascuns.

`Ctrl+Shift+P` → „Prompt master” arată detaliile. `./ARGUS --prompt` afișează originalul fără pornirea modelului. Sursa se află în `prompts/ARGUS_MASTER_SYSTEM.md`, are 104.568 octeți și amprenta `9515014aadcb93b43fde7e9774b1fe296184539748ce2bd31cdda047311afc5a`. Celelalte două documente din `prompts/` sunt surse istorice. Enumerarea capabilităților într-un prompt nu le implementează.

## Voce și conversație

| Control | Efect |
|---|---|
| F4 sau Microfon | Deschide microfonul pentru o întrebare. A doua apăsare finalizează replica. În timpul răspunsului, preia cuvântul. |
| F7 sau Dialog | Activează conversația pe rând. Ascultarea se reia după terminarea redării. |
| Clic pe A din chat sau Ctrl+F7 | Deschide emblema mărită lângă transcriere. Revino cu butonul Editor. |
| F9 | Suspendă sau reia redarea. |
| Esc sau Oprește vocea | Oprește sunetul și reascultarea automată. Dacă modelul încă scrie, un al doilea Esc îi poate opri generarea. |
| Difuzorul din panoul de chat | Comută citirea răspunsurilor la întrebări scrise în modurile Ask, Review și Plan. În timpul redării, același buton oferă pauză. |
| Enter în chat | Trimite o cerere separată. Shift+Enter inserează o linie. |
| Ctrl+Enter când modelul răspunde | Adaugă o precizare la cererea activă din conversația curentă și reia generarea sub același ID. |

În paleta Ctrl+Shift+P caută „Citește ultimul răspuns” sau „Timpi de răspuns și voce”. Timpii pentru ultima replică apar după evenimente reale. Semnul „—” indică o măsurătoare indisponibilă.

La pornire, microfonul este închis. Intrarea vocală folosește exclusiv Ask. Textul recunoscut se salvează și dacă modelul conversațional lipsește. Ciorna scrisă este independentă de transcriere. Replica ARGUS este afișată în flux și rămâne în istoric. Citirea omite blocurile delimitate de cod. Poți continua să scrii în IDE.

Vezi [configurarea și limitele vocii](docs/VOCE.md) pentru biblioteci, modele și gestionarea datelor.

## Sistem

Executabilul este construit pentru Linux x86_64 cu glibc 2.39 sau mai nouă și libstdc++ cu GLIBCXX_3.4.30. Sunt necesare o sesiune X11 cu DISPLAY activ și bibliotecile libX11.so.6, libGL.so.1, libcairo.so.2 și libasound.so.2. Se recomandă fonturile DejaVu Sans și DejaVu Sans Mono. Calea GLX folosește OpenGL 3.3. Parametrul `--cpu` schimbă modul de desenare. Biblioteca libGL rămâne legată în ambele moduri.

Interfața, motorul de particule, gestionarea fișierelor și inferența rulează în același proces. Aplicația folosește direct X11 și nu include browser sau server de inferență. Pe Wayland merge prin XWayland. Git și cititorul de arhive sunt incluse în program.

Aceste programe sunt folosite numai dacă le ai și le ceri: `git` pentru lucrul cu un server, `cargo` pentru proiecte Rust, un serviciu lingvistic, `gdb` și libpoppler-glib.so.8 pentru PDF.

## Registrul din IDE

Apasă `Ctrl+Shift+P` și caută „Stadiu ARGUS”. Poți filtra după ID, titlu sau stadiu. Apasă Enter pentru detalii. Aceleași date se pot exporta în terminal cu `./ARGUS --registru 361`. Argumentele acceptate sunt 361 pentru codul complet, 243 pentru lotul inițial de lucru, 118 pentru restul cerințelor, 541 pentru probe și 263 pentru deciziile istorice. Dacă redirecționezi ieșirea într-un fișier CSV, folosește o cale nouă. Cele două registre originale din directorul `docs` sunt încorporate la compilare.

## Funcții reunite în aceeași aplicație

### Monitorul sistemului

În panoul inferior alege „Monitor” sau caută comanda în paletă. Panoul păstrează până la 60 de observații la intervale de circa o secundă. Valorile se referă la sistem, la discul proiectului și la interfața de rețea selectată. La închiderea panoului se oprește colectarea. Valoarea RAM din grafic este cea utilizată pe mașină. Algoritmul care acceptă un model examinează și limitele de memorie aplicate procesului.

GPU și VRAM apar când driverul AMD expune contoarele DRM prin sysfs. Un câmp fără date rămâne nemăsurat. ARGUS nu pornește un utilitar extern de monitorizare. [Captură din aplicație](media/Monitor.png).

### Jurnalul Forge

Deschide un fișier `.jsonl` salvat în proiect. În paletă alege „Forge · grafic loss din jurnalul JSONL deschis”. Panoul urmărește fișierul pe un fir separat, la intervale de circa o secundă. Citește până la 4 MiB, maximum 64 KiB pe rând. Selecția folosește ultimul ID de rulare Forge valid. Sunt păstrate cel mult 240 de puncte. O linie incompletă este ignorată până la următoarea actualizare. Închide panoul sau revino la Ieșire pentru a opri citirea.

Un exemplu de înregistrare pentru formatul de intrare este

```json
{"kind":"forge","id":"rulare-1","status":"running","progress":{"phase":"training","step":18,"total_steps":80,"loss":0.41,"checkpoint":"pas-18"}}
```

Câmpul opțional `progress.time` indică secunde Unix. Citește valoarea raportată de antrenor. Graficul nu pornește antrenarea. Numele checkpointului este informativ.

### Fragmente de cod VSIX

Caută „Extensii” în paletă și indică o cale relativă către un VSIX din proiect. La confirmare ARGUS stochează numai textele fragmentelor și informațiile de identificare în `fragmente.json` din starea proiectului. Solicitările pentru un host executabil sunt refuzate. Limita la intrare este 16 MiB. Sunt acceptate cel mult 64 de pachete cu un total de 4 MiB după serializare.

Alege „Fragmente VSIX” pentru a insera în editor. Valorile implicite sunt completate, iar primul loc de completat este selectat. O nouă importare a aceluiași ID actualizează pachetul. Poți dezactiva sau elimina fragmentele din paletă. Nu există încă un catalog Open VSX sau compatibilitate generală cu extensiile VS Code.

## În editor

În modul modal, `q` pornește sau încheie o macrocomandă. Apasă `i` pentru inserare sau `a` pentru inserare după cursor. Poți include navigare, selecție, lipire, ștergere, indentare și text Unicode. Apasă Esc pentru a încheia inserarea. `@` redă înregistrarea și `.` repetă ultima secvență de inserare sau comanda `x`. `u` anulează o redare dintr-o singură operație. După 512 operații sau 64 KiB de text înregistrarea se anulează. Undo în timpul înregistrării o anulează.

În paletă caută „Configurează Alt”. Scrie `r = recent` sau `shift+r = recent`. Pentru eliminare lasă liberă partea de după semnul egal. În terminalul interactiv combinațiile merg la PTY.

| Operație | Acces |
|---|---|
| Deschiderea unui fișier sau a paletei de comenzi | Ctrl+P sau Ctrl+Shift+P |
| Registrul celor 243 sau 361 de poziții | Memorie → Stadiu ARGUS |
| Salvare curentă sau a tuturor filelor | Ctrl+S sau Ctrl+Shift+S |
| Căutare locală, rezultat următor, căutare în proiect | Ctrl+F, F3, Ctrl+Shift+F |
| Adaugă selecții sau selectează toate aparițiile | Ctrl+D sau Ctrl+Shift+L |
| Linie, semn de carte, rezultat următor sau anterior | Ctrl+G, Ctrl+M, F8 sau Shift+F8 |
| Două file alăturate | Deschide două fișiere și apasă pictograma din capătul barei de file |
| Mod normal sau editare obișnuită | F6 |
| Intră în inserare, revino, înregistrează, redă | i, Esc, q, @ |
| Comenzi în modul normal | h, j, k, l, 0, $, g, G, a, x, u și punct |
| Focalizare asistent și rând nou în mesaj | Ctrl+J și Shift+Enter |
| Terminal nativ | Butonul Terminal sau paleta de comenzi |
| Copiază ecranul terminalului, lipește, acceptă conținutul oferit de terminal | Ctrl+Shift+C, Ctrl+Shift+V, Ctrl+Shift+O |
| Emblemă mare și revenire | Clic pe A, apoi Esc |
| Previzualizare tabel sau fișier | Paleta de comenzi, săgeți, tastele + și -, Esc |

Căutarea structurală folosește sintaxa Rust. Pentru înlocuire, scrie `vechi => nou`. Modul Lot al asistentului include maximum șase file salvate și aproximativ 13 000 de octeți de sursă. Respinge căile care nu apar în context, fragmentele absente, ambigue sau suprapuse. Revizuiește întotdeauna diferențele înainte de aprobare.

### Agent și sarcini locale

În chat, selectează „Agent” și scrie obiectivul. ARGUS citește, caută și pregătește modificările în mai mulți pași. Cargo rulează pe o copie izolată. Uneltele MCP se cheamă numai dacă le-ai aprobat. La final vezi toate diferențele și le aprobi o dată. Dacă un pas nu se poate face, se oprește și spune de ce.

Serverele MCP se scriu în `.argus/mcp.json`. Un server local are `command` și `args`. Un server la distanță are `url` și, dacă cere o cheie, `headers`. Scrie cheia ca `"Authorization": "Bearer ${CHEIA_MEA}"`, iar valoarea rămâne în variabila de mediu, nu în proiect. Conectarea prin pagină de autentificare nu este inclusă.

`Ctrl+Shift+P` → „Sarcini locale” arată încercările din `jobs.sqlite3`. Jurnalele, dovezile SHA-256 și seturile de date se află în `jobs/<ID>/<încercare>/`. Operațiile obișnuite repornesc de la început. Predictorul CPU reia ultimul checkpoint valid pe aceleași date. Dacă sursa diferă, pornește un job nou.

„CI local” rulează la cerere verificarea formatării, check, Clippy, build și test. Se oprește la primul eșec. Sunt necesare Cargo și uneltele respective cu dependențele în cache. Se copiază fișierele vizibile în explorator, maximum 1 GiB. Sunt excluse fișiere ascunse, legături simbolice, foldere generate și unele chei. Dacă proiectul depinde de aceste fișiere, copia poate fi incompletă. Se impun restricții Landlock v3 și seccomp, limite pe proces și termen de 15 minute per etapă. Un sistem incompatibil poate refuza lansarea. Folosește numai proiecte de încredere. Aceste restricții nu acoperă terminalul manual sau depanatorul.

### Servicii locale pentru editor

Alege „LSP · pornește serviciul pentru limbajul deschis”. ARGUS caută pe calculator rust-analyzer, Pyright, clangd, gopls sau alt serviciu potrivit și îl pornește. Pentru Rust instalează-l cu `rustup component add rust-analyzer`. Pentru depanare alege „DAP · pornește depanatorul local gdb”. Este nevoie de gdb 14 sau mai nou. Te poți conecta și la un serviciu pornit de tine, printr-un socket Unix sau o adresă loopback.

În editor, `Ctrl+Space` deschide completări, `F12` navighează la definiție, `Shift+F12` caută referințe, `Alt+Stânga` revine și `F2` redenumește. Salvează fișierele înainte de editări în lot. Sesiunea refuză comenzile automate și operațiile de resurse ale serverului. Aprobarea unei cereri workspace/applyEdit expiră după 90 s.

Înainte de depanare, pornește gdb sau conectează alt adaptor și alege din paletă programul compilat din proiect. Lansarea necesită confirmare. `F9` în editor comută un punct de oprire. În chat sau la redarea vocii, F9 controlează pauza audio. `F5` continuă, `F10` trece peste apel, `F11` intră, `Shift+F11` iese, `Shift+F5` solicită oprirea. În stivă selectează un cadru pentru variabile. Expresiile pot avea efecte secundare. O conexiune pierdută nu certifică oprirea procesului.

### Git local

„Git · server” aduce și trimite modificări cu programul `git` și cheile tale. Înainte de trimitere vezi exact commiturile. Istoricul de pe server nu este rescris forțat. „Git · revizuiește ramura” cere modelului local o părere despre schimbări.

Panoul Git are operații de indexare pe fișier sau fragment. Alege „Commit din index” pentru previzualizare și confirmare. Se folosește identitatea Git deja configurată. Operația este locală, fără semnare sau hooks. Schimbarea ramurii cere proiect curat și reîncarcă documentele deschise.

„Rezolvă în trei coloane” compară fiecare bloc cu marcaje Git. Coloana de mijloc conține baza când fișierul include marcaje `diff3`. Dacă marcajele conțin doar două variante, lipsa bazei este vizibilă. Alegerea se face per bloc, apoi compari modificările înainte de a scrie. Indexarea rezultatului este separată.

Într-un depozit cu director `.git` propriu, ARGUS păstrează o copie înainte de adăugarea unui fișier sau fragment în index. „Revino la indexul anterior” cere confirmare, verifică amprentele HEAD și index și restaurează selecția precedentă. Nu modifică fișierele de lucru. Pentru worktree-uri cu `.git` indirect rămâne disponibilă adăugarea în index fără acest mecanism. Copiile sunt locale în `git-index/`.

## Date și modele

În Modele poți pregăti un candidat GGUF, evalua modelul curent pe un fișier JSONL sau compara ambele modele pe aceleași cazuri. Setul inclus are 31 de întrebări și pornește cu „Modele · ce știe fiecare”. Fișierul `docs/evaluare.jsonl` este acel set. Fiecare caz are câmpurile `id`, `skill`, `prompt`, `expected` și `score`. Scorurile acceptate sunt `exact`, `contains` și `json`. Niciun apel propus într-un răspuns JSON nu se execută. Pentru promovare sunt necesare un raport nemodificat pe perechea curentă, cel puțin o reușită a candidatului, zero regresii pe cazurile comparate și aprobarea utilizatorului. Limitele p95 active trebuie respectate, iar planul de evaluare trebuie să rămână identic.

Pregătirea datelor prin Forge primește un fișier JSONL din proiect, cu `repository`, `license` și exemple `text`, `messages` sau `prompt` plus `completion`. Scanarea de secrete este euristică. Verifică manual conținutul și drepturile de utilizare. Fișierele de evaluare au altă schemă. Limitele și funcțiile rămase sunt în [HANDOFF.md](HANDOFF.md).

## Compilare și verificare la utilizator

Sunt necesare Cargo și Rust, gcc, g++, ar și bibliotecile de sistem. Manifestul declară Rust 1.90. Compilarea livrată s-a făcut cu Rust 1.100.1. Pe un sistem fără cache, prima compilare va necesita acces la registrul Cargo. Motorul llama.cpp și sursele de desenare sunt în arhivă.

```sh
cargo build --locked --release --workspace
cargo test --locked --workspace --release
```

A doua comandă rulează testele. Compilarea generează `target/release/argus-nativ` în configurația Cargo implicită. Poți limita compilarea motorului prin variabila `ARGUS_BUILD_JOBS`.

## Randare din cod

```sh
./ARGUS --icon argus-icon.png
./ARGUS --emblema argus-4k.png
./ARGUS . --captura editor.png
./ARGUS . --film cadre-noi
```

Primele două comenzi generează PNG direct. Celelalte folosesc fereastra X11. Exportul de film scrie 375 de cadre numerotate la 30 fps și pista demonstrativă Dialog.pcm (mono, 16 kHz, S16LE) într-un director nou. Nu pornește modelul. Demonstrația inclusă a fost exportată direct cu executabilul curent. Comanda opțională `./ARGUS --mp4 argus.mp4` folosește biblioteca nativă libx264.so.164 și pista demonstrativă AAC. Am verificat decodarea celor 375 de cadre și a pistei audio. Antetul x264 și informațiile de licență sunt în `engine/x264`. Interfața își calculează animația în timp real și nu citește filmul.

## Ce este inclus

[HANDOFF.md](HANDOFF.md) conține starea tuturor cerințelor de cod, a probelor și a reperelor istorice. `docs/ARGUS_Stadiu.csv` păstrează cele 361 de poziții și dovezile în cod. Rezultatele sondei CPU sunt în `docs/DIAGNOSTIC.md`.

- `src` conține interfața, editorul, sesiunile, operațiile de proiect, evaluarea și integrarea motorului.
- `cpp` conține componentele native ale interfeței, biroul, sticla și legătura spre motorul C/C++.
- `core` conține documentele, planificarea, geometria și biblioteca Rust cu interfață C.
- `engine` conține sursele C/C++ folosite din llama.cpp la revizia `6050b467c07a95c7b87debd4ddac2f8ba8d9b807` și licența aferentă.
- `particles` conține animația și geometria emblemei extrase din referința furnizată. `media` conține exporturile.
- `docs` conține registrele, sursele cerințelor și datele pentru reproducerea verificărilor. `LICENSE`, `docs/ORIGINAL_LICENSE`, `engine/LICENSE` și inventarul bibliotecilor păstrează informațiile de licențiere. Desenul și materialele originale rămân ale titularilor lor.

Arhiva este o versiune de lucru a ediției native. Pentru reluare începe cu [HANDOFF.md](HANDOFF.md).

