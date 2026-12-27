# Cum primește echipa codul din proiect

## De la o țintă la surse

1. Salvează fișierele. Scrie obiectivul echipei folosind numele funcțiilor sau tipurilor relevante. Cu planul oprit, apasă **Surse comune** sau `Ctrl+Shift+P` în vederea echipei.
2. Alege **Atașează sursele după obiectiv**. Căutarea rulează în fundal. Butonul devine **Surse active** când selecția a fost acceptată. Consultă **Jurnal** pentru numele fișierelor, liniile și versiunile trimise.
3. La fiecare pas, agentul primește fragmentele în câmpul `project_excerpts`. Citește separat pagina fișierului său. Datele celorlalți agenți și sursele comune nu acordă drepturi de scriere.
4. Dacă revizia de pe disc nu mai corespunde, pasul care încearcă să o citească este refuzat. Pune echipa în pauză, actualizează sau retrage sursele și reia agentul. Schimbarea obiectivului retrage selecția. După închiderea IDE-ului trebuie să o atașezi din nou. Jurnalul păstrează referințele.

## Editor, diagnostic și Plan

În editor, `Ctrl+Shift+P` deschide comenzile **Caută în indexul surselor** și **Rezumat Wiki.md**. Wiki este o listă locală de definiții detectate cu expresii regulate. Un fișier fără definiții recunoscute poate fi căutat după conținut.

În **Plan**, ARGUS caută din nou sursele când o cerere ajunge la execuție. Din fișierul activ la înregistrarea cererii se pot adăuga până la două diagnostice LSP. Documentul trebuie să fie salvat, deschis și sincronizat cu o versiune explicită a serviciului. **LSP · explică diagnosticele cu Plan** pregătește întrebarea în chat. Verifică textul și trimite-l. Un diagnostic retras în timpul căutării invalidează selecția. Plan tratează mesajele ca date. Numai modul Agent poate propune folosirea instrumentelor.

Lista de după răspuns arată sursele oferite modelului. Formatul unei referințe este `[fișier#prima-ultima sha256=amprentă]`. Numerotarea începe la 1. Amprenta identifică fișierul integral din care s-au selectat liniile. O citare corectă nu garantează concluzia modelului.

## Stocare și limite

- Datele se află în directorul privat al proiectului. `context-v1.sqlite3` stochează termenii, amprentele, pozițiile și simbolurile. Termenii pot fi sensibili. `Wiki.md` se scrie doar la cererea utilizatorului. Filtrele pentru secrete sunt euristice.
- La căutare se citesc din nou sursele eligibile. Blocurile de câte 24 de linii se actualizează individual în aceeași tranzacție SQLite. Un fișier șters este eliminat din index la următoarea actualizare. O eroare de acces la index activează căutarea lexicală directă. Rezultatul indică metoda folosită.
- Sunt luate în calcul cel mult 8.000 de fișiere, 1.000.000 de octeți pe sursă și 128 MiB în total, în limitele enumeratorului de proiect. Selecția folosește până la 18 termeni, maximum șase înregistrări și 5.120 de octeți, cu tot cu referințe. O linie peste 1.000 de octeți poate fi omisă. Modelul aplică separat limita sa de context. Căutarea este lexicală, cu ordonare BM25 și prioritate pentru simboluri.
- Verificările reproductibile sunt în [testele indexului](../src/context_index/tests.rs), [clientul LSP](../src/language.rs) și [testele echipei](../src/team/tests.rs). Rezultatele acestei ediții sunt în [diagnostic](DIAGNOSTIC.md).

