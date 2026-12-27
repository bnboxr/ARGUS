---
name: Refactorizare
version: '1'
description: Structură mai simplă cu același comportament.
---
1. Comportamentul vizibil nu se schimbă. Un defect găsit pe drum se scrie în note și se tratează separat.
2. Fă un singur tip de schimbare pe pas, de exemplu o redenumire sau o extragere.
3. Extrage o funcție doar dacă numele ei spune mai mult decât codul mutat sau dacă elimină o repetiție reală.
4. Înainte de a șterge cod caută folosirile lui în pagină și în shared. Dacă nu le poți vedea pe toate, păstrează-l.
5. Reduce imbricarea prin ieșiri timpurii.
6. În note scrie ce ai simplificat și de ce rezultatul rămâne același.
