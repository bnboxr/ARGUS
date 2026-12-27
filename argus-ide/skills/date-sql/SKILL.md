---
name: Date și SQL
version: '1'
description: Interogări parametrizate și migrări care nu pierd date.
forbid: ["DROP TABLE", "TRUNCATE"]
---
1. Trimite valorile ca parametri. Nu construi interogări prin lipire de text.
2. Un UPDATE sau DELETE are întotdeauna o condiție WHERE verificată.
3. Schimbările care depind una de alta stau în aceeași tranzacție.
4. O migrare adaugă întâi, copiază apoi și păstrează datele vechi. Descrie în note cum se revine.
5. Verifică dacă filtrul și sortarea au un index potrivit și ce se întâmplă cu valorile NULL.
6. În note scrie câte rânduri poate atinge operația în cazul cel mai rău.
