# ARGUS IDE 9.4 · verificări tehnice

Pachet pentru Linux x86_64, pregătit la 26 decembrie 2026. Probele au rulat pe un server cu 4 fire de procesor, fără placă video, fără microfon și fără difuzoare. Timpii de aici nu descriu calculatorul tău.

## Teste

167 din 167 de teste automate trec pe codul acestui pachet (`cargo test --release --locked --workspace`): 17 pentru nucleu și 150 pentru aplicație. Alte 10 cer un ecran, sunet, unelte externe sau rețea și se pornesc separat.

| Test pornit separat | Pe acest cod |
|---|---|
| Folosire la întâmplare, cu ecran | trecut, 239 s |
| Depanator gdb: oprire la un punct și variabile | trecut |
| Pyright și rust-analyzer: erori și navigare | trecut |
| Listarea a 100.000 de fișiere | 52 ms |
| Deschiderea unui fișier de 40 MB | 88 ms |
| O tastă în fișierul de 40 MB | 1,7 ms |
| Salvarea fișierului de 40 MB | 441 ms |

Testele de voce, de cuvânt de trezire și descărcarea din a doua sursă au trecut pe versiuni anterioare din aceeași zi. Testul cu dispozitive audio nu a putut rula aici.

## Folosire la întâmplare

8.000 de pași aleși la întâmplare din toate comenzile, tastele și clicurile, cu trei porniri diferite. Programul nu a căzut niciodată. Separat, fiecare comandă din paletă a fost pornită o dată.

## Modele locale reale

| Probă | Rezultat |
|---|---|
| Descărcare din a doua sursă, cu prima oprită | 484 MB verificați prin SHA-256 în 8 s |
| Evaluare, modelul de 0,6 miliarde de parametri | 4 răspunsuri corecte din 31, pe o versiune anterioară din aceeași zi |
| Evaluare, modelul de 4 miliarde de parametri | 16 răspunsuri corecte din 31 |

Întrebările cer un răspuns exact și sunt aceleași pentru toate modelele. Un răspuns bun ca idee, dar scris în altă formă, este numărat ca greșit.

Prima evaluare a modelului de 4 miliarde a dat 14 din 31, cu zece răspunsuri goale. Modelul se oprea înainte de primul cuvânt, iar în chat apărea „Modelul nu a produs text”. Motorul cere acum următorul cuvânt posibil și nu a mai rămas niciun răspuns gol. Modelul greșește în continuare la întrebări de Rust, SQL și planificare. Verifică ce propune.

## Lucru peste noapte

Obiectivul „Adaugă funcția perimetru, cu test” a rulat cu modelul de 4 miliarde pe un proiect Rust mic. După 15 minute, ARGUS propunea funcția cu testul ei și un fișier separat de teste. Criticul a acceptat ambele modificări, cu o observație pe care nu a putut-o susține din fișier, iar Cargo check și testele treceau în copia izolată. Proiectul a rămas neschimbat până la aprobare.

Încercările dinainte au eșuat: una a raportat „gata” fără funcția cerută, alta a scris un test cu același nume ca funcția verificată. Ambele cazuri sunt acum recunoscute de program. Proba reușită este una singură, pe un obiectiv mic, făcută înaintea ultimei reparații a răspunsurilor goale.

## Voce

Vocea naturală a pornit din pachet cu rețeaua oprită. Toate cele zece voci au fost sintetizate. Prima propoziție a fost gata în 0,6 până la 0,8 s după încărcarea modelului, timp în care pe același procesor lucra și modelul de chat. Celelalte măsurători sunt în [ghidul vocii](VOCE.md).

## Unelte externe reale

- rust-analyzer și Pyright au pornit direct din ARGUS și au dat diagnostice și navigare.
- gdb a oprit un program la un punct ales și a arătat variabilele.
- Trimiterea, aducerea și ramurile divergente au fost probate cu un server Git local.
- Instalarea, revenirea la versiunea anterioară și dezinstalarea au rulat într-un cont de probă.
- Verificarea de securitate a surselor ARGUS cu lista osv.dev nu a găsit dependențe vulnerabile cunoscute.

## Forge

Modelul de 0,6 miliarde de parametri a fost antrenat pe procesor cu 36 de exemple. A preluat stilul din exemple, dar alte răspunsuri au devenit mai slabe. Un set atât de mic arată numai că antrenarea merge.

## Ce trebuie confirmat pe calculatorul tău

1. Microfonul, difuzoarele, „Hey ARGUS” și întreruperea prin voce.
2. Cât de naturală ți se pare vocea.
3. Viteza modelului și a interfeței, mai ales cu placa ta video.
4. Prima descărcare a recunoașterii vocale Whisper. Sursa ei nu a fost accesibilă din mediul de probă.
5. Pornirea la oră a lucrului peste noapte. Fișierele systemd au fost verificate cu `systemd-analyze`, dar ceasul nu a fost lăsat să le pornească.
6. Compilarea izolată a proiectelor. Cere un nucleu Linux cu Landlock.

## Dovezi dinaintea integrării

`probe/CPU.json` separă o expirare de completare și o rulare reușită pe o compilare mai veche. Cererea finală a acelei rulări a durat 83,57 s după pregătirea prefixului. Întreaga probă a durat 1.355,83 s. Cele șapte amprente de prefix sunt doar date de identificare, fără stări KV importabile. Cazurile de transport cu intrare sintetică sunt marcate separat în același fișier.

`probe/CAZURI.csv` conține 312 rezultate Rust, 231 rezultate Python și 55 de controale de interfață sau model din proiectul anterior. Servește drept evidență pentru migrarea testelor. Niciunul dintre aceste rezultate nu validează versiunea curentă. Aceste înregistrări nu se adună la cele 541 de poziții din registrul de probe.
