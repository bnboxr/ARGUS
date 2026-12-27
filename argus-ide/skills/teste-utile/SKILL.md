---
name: Teste utile
version: '1'
description: Teste care pică atunci când comportamentul este greșit.
forbid: ["#[ignore]", ".skip(", "assert!(true)", "assert True"]
---
1. Pentru fiecare test scrie întâi ce defect ar descoperi. Un test care nu poate pica nu ajută.
2. Acoperă cazul obișnuit, o limită și o intrare invalidă.
3. Verifică rezultatul exact. Nu verifica doar că funcția a rulat.
4. Testele nu depind de ordine, de oră, de rețea sau de fișiere personale.
5. Nu slăbi și nu șterge o verificare existentă ca să treacă. Un test care pică din cauza codului se raportează prin signal sau note.
6. În note scrie ce cazuri au rămas neacoperite.
