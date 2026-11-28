# `spec/` — documentele care guvernează proiectul

Aceste fișiere sunt **sursa de adevăr** și trăiesc în git, nu pe un disc local.
Dacă un document există și în altă parte, versiunea din acest director câștigă.

| Fișier | Ce este | Autor |
|---|---|---|
| `ARGUS-SPEC-v1.md` | specificația generală, 23 de secțiuni | proprietarul |
| `ARGUS-PHASE-I-BOOT.md` | contractul Fazei I, 13 secțiuni | proprietarul |
| `ARGUS-BOOT-MANAGER-VISUAL.md` | contractul vizual + amendamentele din 2026-11-19 și 2026-11-27 | proprietarul |
| `boot-trust-model-v1.md` | lanțul de încredere L0–L7, manifeste, chei, anti-replay | arhitectul de securitate |
| `capability-model-v1.md` | modelul de capabilități al kernelului (Faza II) | arhitectul de securitate |

## Regula

Un document care descrie o țintă nu dovedește o stare de fapt. Fiecare componentă
se consideră realizată numai după implementare, integrare și testare, iar dovada
stă în `artifacts/` — jurnal serial sau captură QEMU, nu rezumat.

Documentele scrise de echipă (nu de proprietar) sunt propuneri până când
proprietarul le ratifică; cele marcate ca decizie a proprietarului, cu dată, au
fost ratificate în chat.
