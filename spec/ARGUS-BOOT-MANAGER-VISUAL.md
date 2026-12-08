# ARGUS — BOOT MANAGER & CINEMATIC BOOT ANIMATION
## Specificație vizuală și tehnică obligatorie

> Sursă: proprietarul, 2026-11-08. Contract vizual pentru Faza I. Înlocuiește orice direcție vizuală anterioară a echipei.

---

## AMENDAMENT — decizia proprietarului, 2026-11-19

Proprietarul a furnizat referința care lipsea și a hotărât astfel, în chat:

> „Păstrează exact culorile și așezarea din poza OXR, dar pune numele și emblema ARGUS în loc de OXR."

**Referința care guvernează acum:** `shared/design/reference/boot-manager-reference-1920x1080.png` (1920×1080 real, verificat din IHDR).

Ce **înlocuiește** textul de mai jos din acest document:

- **§1 Paleta** — nu se mai folosesc `#08090B`, `#D40020`, `#FF1735`, `#292D34`, `#BFC6CE`. Paleta se ia măsurat din referință: fundal `#02060D`, ridicare `#030E1A`, linii `#0A2E3D`, accent `#38BBDE`, selecție `#17759B`, muchie selecție `#41D5F8`, marcă `#D7FFFF`. Nu se inventează nuanțe.
- **§2 Fundal** — rămâne fără planetă, munți, peisaj, nori; dar fundalul este navy-ul din referință cu grilă fină și puncte de constelație, nu negru mat uniform.
- **§3 Panou** — se înlocuiește cu panoul din referință: dreptunghi cu colțuri rotunjite, bordură subțire, etichetă cu crestătură sus (`CHOOSE AN OPERATING SYSTEM`), paranteze verticale pe muchia stângă. Fără ramă metalică industrială.
- **Butoane** — referința are **patru** intrări de text simplu, fără pictograme și fără descrieri. Se respectă referința.
- **Emblema** — rămâne emblema ARGUS, în limbajul grafic al referinței (plată, geometrică, mint), nu litera A metalică 3D cu iris roșu.

**Emblema aleasă — decizia proprietarului, 2026-11-19:** varianta B, „A-ul cu ochiul" — `shared/ideas/argus-mark-b-eye.png`. Un A geometric plin, cu un ochi în contraformă sub triunghiul superior. Se randează din cod ca poligoane în cutia măsurată de 383 × 500 px (x 1207..1589, y 226..725) din `shared/design/boot-manager-spec-v1.md` §1.12. Varianta A (`argus-mark-a-monogram.png`) nu se folosește. Imaginea este referință de formă, nu resursă de afișat.

---

## AMENDAMENT FINAL — decizia proprietarului, 2026-11-27

> „aplica inlocueste tot ce este vechi cu actualul tar"

Designul **EMBER** din pachetul `design/argus-os-v30-slim-rev22/` (tema GRUB
`obsidian-os-v30-GRUB-SLIM`) **înlocuiește toată direcția vizuală anterioară**:
paleta roșie din §1, fundalul negru mat din §2, panoul din §3, referința teal OXR
din `shared/design/reference/` și emblema „A cu ochi" de mai sus.

Ce se respectă din pachet, ca valori exacte (din `theme.txt`):

- desktop `#050505`, ramă teșită cu muchie portocalie arsă — **corectat 2026-12-08:** valoarea din pachetul de referință nu este cea implementată. Codul desenează `#080808` (`shared/src/ember.rs`, `const DESKTOP`), iar captura QEMU `artifacts/screens/bootmenu-ember-1920x1080.png` măsoară `#080808` în patru puncte. Măsurătoarea câștigă; `#050505` rămâne doar istoric, ca valoare a pachetului GRUB din care a fost derivat designul.
- meniu la 24% stânga / 33% sus / 52% lățime / 40% înălțime
- rânduri de 42 px, padding 10, spațiere 9, icon 25×25 cu 15 px spațiu
- text rând `#e6d9cc`, selectat `#fff1dc`
- bara de sus cu marca `A`, despărțitor hașurat; subsol `ARGUS // boot sequence ready`

**Regula care nu se schimbă:** tema GRUB din pachet este un `background.png` de
415 KB cu butoane invizibile deasupra. La ARGUS **nu** se blitează nicio imagine de
fundal — rama, glow-ul, marca, rândurile și textul se randează din cod. Implementarea
dovedită: `bootmenu-ember-1920x1080.png`, commit `4d92c33` pe branch-ul `ARGUS`.

Textele care afirmă ceva fals se corectează, nu se copiază: `GRUB BOOT MENU` devine
`ARGUS BOOT MENU`.


Ce **rămâne valabil**: regula absolută de la §10 (imaginea este referință, nu fundal desenat pe ecran; totul se randează din cod), cerința de animație procedurală, interzicerea GIF/video/progres fals, cerința de capturi QEMU reale pentru acceptare și cerința ca animația să folosească timp monoton.

Secțiunile 8 (cele șase faze de animație) rămân valabile ca **structură narativă**, dar se remontează pe emblema nouă și pe paleta nouă: fără iris roșu, fără roșu în nicio fază.

**REFERINȚĂ:** *(Rezolvat 2026-11-19 — fișierul se află acum în `shared/design/reference/boot-manager-reference-1920x1080.png`. Imaginea generată de echipă, `shared/ideas/bootmanager-A.png`, NU este referință și nu se folosește.)*

**OBIECTIV:** Reproducerea cât mai fidelă a aspectului din imagine, cu fundal negru mat și toate componentele vizuale implementate prin cod.

**REGULĂ ABSOLUTĂ:** Imaginea furnizată este referință vizuală, nu resursă de desenat pe ecran. Interzis: captura completă ca fundal, butoane invizibile suprapuse, videoclip/GIF în locul animației.

## 1. IDENTITATE VIZUALĂ
Premium, cinematografic, întunecat, tehnologic, metalic.
- Fundal principal: `#08090B`
- Suprafețe secundare: `#101216`, `#171A20`
- Metal închis: `#292D34` · Metal deschis: `#BFC6CE` · Reflexii argintii: `#E5EAF0`
- Roșu ARGUS: `#D40020` · Roșu luminos: `#FF1735`
- Text principal: `#F2F3F5` · Text secundar: `#A0A4AE`

Roșul apare doar în zone de accent: selecția activă, irisul emblemei, anumite contururi, reflexii foarte controlate. Fără fundal roșu, gradienți roșii masivi, efecte luminoase excesive.

## 2. FUNDAL NEGRU MAT
Fundal negru mat uniform sau cu variații extrem de subtile de luminanță. Se elimină complet: planeta, munții și rocile, peisajul de la orizont, suprafața reflectorizantă inferioară, norii, ceața, fundalul cosmic. Nu se înlocuiesc cu alte decoruri. Toată atenția asupra panoului, emblemei, butoanelor și animațiilor.

## 3. PANOU PRINCIPAL
Panou central lat, simetric; ramă metalică exterioară; colțuri geometrice complexe, industrial-futuriste; interior din sticlă fumurie foarte închisă; bordură argintie discretă; contur interior roșu foarte subțire; reflexii metalice doar pe muchii; umbre moi pentru adâncime; aspect tridimensional din mai multe straturi de randare.

Panoul nu trebuie să arate ca un dreptunghi simplu cu bordură roșie. Rama se construiește din forme geometrice, poligoane, gradienți, linii antialias și iluminare controlată.

La 1920×1080 geometria se dimensionează proporțional cu imaginea furnizată; la alte rezoluții, scalare uniformă cu păstrarea proporțiilor.

## 4. EMBLEMA ARGUS
Partea stângă: litera A tridimensională din metal argintiu; forme geometrice ascuțite și simetrice; ochi central cu iris roșu; inel mecanic circular în spatele emblemei; reflexii albe și argintii; muchii întunecate pentru profunzime; umbre între straturile metalice; textul ARGUS sub emblemă; inscripția OPERATING SYSTEM sub numele principal.

Emblema nu se realizează doar din linii: materiale din suprafețe umplute, umbre, gradienți, măști și reflexii. Ochiul are iris, pupilă, inele concentrice și zone de lumină cu intensități diferite. Geometria emblemei se descrie în date vectoriale proprii și se randează de motorul grafic ARGUS.

## 5. BOOT MANAGER — MENIUL
Cinci butoane: Start ARGUS · Recovery Mode · Boot Diagnostics · Hardware Info · Firmware Settings.

Fiecare buton: suprafață din sticlă neagră, bordură subțire argintie, colțuri rotunjite controlat, pictogramă albă în stânga, titlu principal, descriere secundară, umbre interioare, reflexie discretă sus.

Butonul selectat: fundal bordo foarte închis, contur roșu luminos, strălucire roșie subtilă, text alb, pictogramă mai luminoasă. Celelalte rămân întunecate și elegante. Fără butoane masive, roșu solid sau elemente nealiniate.

## 6. HEADER ȘI FOOTER
Header: `ARGUS Boot Manager`; în dreapta: UEFI, starea reală Secure Boot, slotul activ și starea acestuia. **Datele nu se inventează și nu se afișează ca active dacă nu sunt verificate.**

Footer: tastele săgeți — selecție; Enter — pornire; F2 — opțiuni; F5 — diagnosticare; F8 — recovery; Esc — revenire. **Fiecare scurtătură trebuie să corespundă unei funcții implementate.**

## 7. MOTOR GRAFIC PROCEDURAL
Renderer propriu cu: framebuffer UEFI GOP; pixel blending și alpha compositing; poligoane umplute; rasterizare antialias; gradienți liniari și radiali; colțuri rotunjite; măști de transparență; reflexii metalice; umbre și glow controlat; pictograme vectoriale; fonturi antialias; transformări geometrice; scalare pe rezoluții; double buffering dacă memoria permite.

Interzis: capturi predesenate folosite drept interfață. Fonturile și resursele auxiliare pot fi preprocesate; elementele interactive și efectele se compun în renderer.

## 8. ARGUS BOOT ANIMATION
Aceeași identitate vizuală, fundal negru mat, fără meniu în timpul animației.
- **Faza I — Darkness:** ecran aproape negru; reflexie metalică foarte slabă în poziția viitoarei embleme.
- **Faza II — Mechanical Awakening:** inelul mecanic începe să se formeze; suprafețe metalice întunecate, iluminate succesiv; mișcare lentă, precisă, controlată.
- **Faza III — ARGUS Formation:** elementele literei A apar progresiv, ca suprafețe tridimensionale care capătă lumină, volum și reflexii; fiecare componentă pare parte dintr-un mecanism real.
- **Faza IV — Eye Activation:** ochiul devine vizibil; irisul roșu se iluminează gradual, cu reflexii și profunzime; pupila rămâne întunecată; puls scurt de lumină, fără flash puternic.
- **Faza V — ARGUS Identity:** inscripția metalică ARGUS apare; literele se dezvăluie printr-o reflexie argintie care traversează suprafața; OPERATING SYSTEM apare subtil dedesubt.
- **Faza VI — Final Handoff:** emblema rămâne stabilă scurt; iluminarea scade treptat; controlul este predat kernelului, coordonat cu mecanismul real de boot, fără întârzieri decorative obligatorii.

## 9. CE ESTE INTERZIS ÎN ANIMAȚIE
Schelete doar din linii; cercuri roșii care se rotesc fără legătură cu mecanica emblemei; efecte neon exagerate; planete sau peisaje cosmice; GIF-uri; videoclipuri prerandate; capturi animate; imaginea completă ca fundal; progres fals; tranziții sacadate; flicker; efecte care ascund blocaje reale de boot.

## 10. CERINȚE DE IMPLEMENTARE
Module separate pentru: geometrie și transformări; rasterizare; materiale metalice; materiale glassmorphism; fonturi și pictograme; emblema ARGUS; butoane și navigare; animație și timeline; randare framebuffer; integrare cu bootloaderul.

Animația folosește timp monoton și interpolare, nu viteza presupusă a procesorului. Interfața și animația pot fi dezactivate pentru modul de diagnosticare.

## 11. ACCEPTARE VIZUALĂ
Capturi reale din QEMU/OVMF, comparate cu imaginea furnizată după eliminarea fundalului cosmic și înlocuirea cu negru mat. Se verifică: forma emblemei, proporțiile panoului, aspectul metalului, calitatea sticlei, culorile, alinierea butoanelor, tipografia, calitatea pictogramelor, comportamentul selecției, fluiditatea animației. Pentru animație se livrează și captură video a execuției reale în QEMU, împreună cu codul sursă al efectelor.

**REGULA FINALĂ:** Boot Managerul trebuie să arate cât mai fidel imaginii furnizate, pe fundal negru mat. Animația transformă aceeași emblemă într-o secvență cinematică procedurală. Nicio captură completă, imagine statică sau înregistrare video nu poate substitui implementarea grafică reală.

## Conflict de rezolvat înainte de cod
Paleta din această specificație (`#D40020`, `#FF1735`) diferă de cea folosită în prima referință generată (`#FF3B30`) — se respectă specificația. Iar referința vizuală originală (cu planetă, munți, suprafață reflectorizantă) lipsește din `shared/`: fără ea, acceptarea „1:1" din §11 nu poate fi măsurată.
