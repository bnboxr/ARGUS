# Chipul ARGUS

Persoana care vorbește este desenată de ARGUS, fără placă video și fără alt program.

- `cpp/render/avatar.cpp` desenează modelul: oase, 34 de expresii, piele, ochi, păr, haină, umbre.
- `src/avatar.rs` transformă textul în sunete, găsește fiecare sunet în vocea produsă și mișcă buzele, sprâncenele, privirea, capul și brațele.
- `media/avatar.bin` este modelul. Se reface cu `docs/avatar/`: `MAKEHUMAN=cale python3 conv.py`, apoi `g++ -O2 -pthread ao.cpp -o ao && ./ao avatar.raw avatar.bin`.

Alegerea vocii alege și chipul: vocile feminine au chip de femeie, cele masculine de bărbat. Din Setări, „Chip” schimbă între persoană și litera A. Cu mișcarea redusă se mișcă numai buzele. În modul economic apare litera A. Pe un calculator lent se desenează mai puține cadre, iar editorul nu așteaptă.

## Precizia buzelor

Proba `sounds_are_found_in_a_known_voice` compară locul găsit pentru fiecare sunet cu locul lui adevărat, în 60 de înregistrări făcute cu espeak-ng (trei voci, două viteze). La 2436 de sunete: abatere mediană 11 ms, 90% sub 39 ms, 95% sub 49 ms. Pentru vocea naturală nu există timpi de referință, deci acolo potrivirea a fost verificată numai cu ochiul, pe filme.

## Licență

Forma corpului, expresiile și oasele vin din datele MakeHuman, publicate CC0 1.0 (Data Collection AB, Joel Palmius, Jonas Hauquier). Codul MakeHuman nu este folosit.
