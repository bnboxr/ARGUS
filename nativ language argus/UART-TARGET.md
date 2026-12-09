# Ținta de acceptare: driver UART în ARGUS

Proprietarul a cerut: primul driver ARGUS să fie pentru un UART simplu — un registru de stare pe care îl citești și un registru de date în care scrii un octet. Memoria și MMIO se proiectează în jurul acestui caz, nu invers.

## Dispozitivul (model minim)
| Registru | Offset | Lățime | Acces | Semnificație |
|---|---|---|---|---|
| STATUS | 0 | 8 biți | citire | bit 0 = un octet e disponibil |
| DATA | 4 | 8 biți | scriere | octetul de transmis |

Bază de dispozitiv: o adresă fixă, declarată în sursă, nu hardcodată în compilator.

## Programul de acceptare
1. Citește STATUS, în buclă, cu un număr maxim de încercări (fără buclă infinită).
2. Dacă octetul e disponibil, citește-l și scrie-l în DATA.
3. Ieșire: 0 dacă s-a transmis, 1 dacă a expirat.

## Cum se dovedește fără hardware
Nu avem un UART fizic. Dovada se face prin execuție, nu prin inspecție:
- harness-ul de test alocă o pagină, o umple cu un STATUS care are bitul 0 setat, rulează imaginea raw ARGUS și verifică **în memorie** că octetul a ajuns la offsetul 4.
- al doilea caz: STATUS fără bitul setat → driverul expiră cu 1, iar harness-ul confirmă că nimic nu a fost scris.

Un driver care nu poate fi dovedit prin execuție nu se raportează ca funcțional.

## Ce trebuie să decidă proiectarea
- cum se declară o regiune de memorie și un registru tipizat, cu offset și lățime;
- cum se exprimă accesul **volatil** (citirea nu are voie să fie eliminată sau reordonată);
- barierele, dacă sunt necesare la acest nivel;
- cine are voie să facă accesul (capabilitate / regiune) și cum se impune limita;
- ce se întâmplă la acces în afara regiunii declarate — eroare de compilare, nu comportament nedefinit;
- cum arată totul în cele două profiluri (Linux ca harness, raw ca țintă reală).
