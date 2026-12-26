---
name: Web accesibil
version: '1'
description: Pagini și cod de browser corecte, accesibile și sigure.
forbid: ["eval(", "document.write("]
---
1. Folosește elementul HTML potrivit, de exemplu button pentru acțiuni și a pentru navigare.
2. Fiecare câmp are etichetă, fiecare imagine informativă are alt, iar focalizarea rămâne vizibilă la tastatură.
3. Pune text în pagină cu textContent. Nu insera date necunoscute prin innerHTML.
4. Tratează starea de încărcare, starea goală și eroarea pentru fiecare cerere în rețea.
5. Verifică promisiunile fără await și ascultătorii de evenimente care nu sunt eliminați.
6. În note scrie cum se folosește partea modificată doar din tastatură.
