# ARGUS — FAZA I: BOOT FOUNDATION
## Specificație tehnică și vizuală completă

> Sursă: proprietarul, 2026-11-08. Document de referință pentru Faza I. Fiecare cerință de aici este un contract de construcție, nu o sugestie.

**Produs:** ARGUS
**Componentă:** ARGUS Boot Foundation
**Prioritate:** Critică
**Obiectiv:** Dezvoltarea unui sistem de pornire UEFI complet, independent, securizat, recuperabil și optimizat, cu Boot Manager propriu și animație cinematică programată.
**Limbaj propus:** Rust `no_std`, cu Assembly unde este necesar. Codul C existent trebuie auditat înainte de orice decizie de migrare sau rescriere.
**Platformă inițială:** x86-64 UEFI.
**Extindere:** ARM64 UEFI, apoi alte platforme compatibile.

## 1. ARHITECTURA GENERALĂ
Trei componente distincte:
- **ARGUS Bootloader Core:** motorul tehnic — inițializare, încărcarea kernelului, configurarea memoriei, verificări de securitate, transferul controlului.
- **ARGUS Boot Manager:** interfața pentru alegerea sistemului, recuperare, diagnosticare, configurare, administrarea opțiunilor de pornire. Echivalent funcțional al unui manager precum GRUB2, dar implementat independent.
- **ARGUS Boot Animation:** secvența cinematică executată după alegerea pornirii și verificarea imaginii kernelului. Separată complet de meniul de boot.

Arhitectura permite separarea motorului de boot de renderer, configurare, animație și instrumentele de diagnosticare.

## 2. ARGUS BOOTLOADER CORE
Aplicație EFI validă, executabilă direct de firmware-ul UEFI. Cerințe obligatorii:
pornire UEFI x86-64; validarea tabelelor și protocoalelor firmware; detectarea volumului de boot; acces FAT32 prin protocoale UEFI; citirea configurației; identificarea imaginilor kernel disponibile; încărcarea fișierelor ELF64; validarea headerelor și segmentelor ELF; detectarea segmentelor invalide sau suprapuse; validarea limitelor și alinierii memoriei; suport pentru imagini kernel compatibile cu protocolul ARGUS; obținerea hărții memoriei; identificarea tabelelor ACPI; obținerea framebufferului prin UEFI GOP; construirea structurii ARGUS BootInfo; predarea adresei framebufferului, hărții memoriei, configurației hardware și informațiilor de boot; apelarea corectă a `ExitBootServices()`; transferul controlului către punctul de intrare al kernelului; tratarea erorilor fără restart forțat inutil; diagnostic serial independent de interfața grafică.

Bootloaderul trebuie să aibă un protocol ABI documentat. Kernelul trebuie să poată verifica informațiile primite și să confirme preluarea controlului.

## 3. SECURITATEA BOOTLOADERULUI
Lanț de încredere verificabil:
compatibilitate UEFI Secure Boot; semnarea executabilelor EFI; verificarea semnăturilor imaginilor kernel; administrarea cheilor publice de încredere; verificarea autenticității manifestelor de boot; SHA-256 sau algoritmi potriviți pentru integritate; protecție anti-rollback; validarea configurațiilor critice; refuzarea executării imaginilor neautorizate potrivit politicii configurate; politici de recuperare pentru imagini invalide; suport TPM 2.0 și measured boot ca obiectiv de integrare; protejarea metadatelor A/B împotriva modificărilor neautorizate; verificarea actualizărilor înainte de activare.

**SHA-256 singur nu constituie autentificare.** Sunt necesare semnături digitale și gestionarea corectă a încrederii. Utilizatorul trebuie să poată administra cheile proprii prin proceduri sigure, documentate.

## 4. CONFIGURAȚII ȘI BOOT ENTRIES
Intrări gestionate: ARGUS normal; ARGUS Recovery; ARGUS Slot A; ARGUS Slot B; Kernel anterior valid; Diagnosticare; Firmware Settings; alte sisteme de operare prin chainloading compatibil UEFI.

Configurațiile permit identificatori unici, intrare implicită, timeout, parametri kernel, politici de securitate, opțiuni de diagnosticare. Configurația este versionată, validată și protejată împotriva coruperii. Modificările persistente sunt explicite și recuperabile.

## 5. ACTUALIZĂRI A/B ȘI ROLLBACK
Două sloturi independente. O actualizare se instalează în slotul inactiv. După verificarea imaginii și a semnăturii, slotul devine candidat la pornire. Bootloaderul limitează numărul de încercări. Kernelul și serviciul de inițializare confirmă pornirea reușită printr-un protocol documentat. Dacă confirmarea nu apare, sistemul revine la imaginea stabilă. Metadatele rezistă întreruperilor de alimentare. Actualizările nu distrug imaginea stabilă.

**Rollback-ul de disponibilitate trebuie separat de protecția anti-rollback de securitate:** revenirea la o versiune vulnerabilă nu trebuie permisă automat. De testat: oprire bruscă, actualizări incomplete, sloturi corupte, eșecuri repetate de pornire.

## 6. RECOVERY ȘI INSTRUMENTE ESENȚIALE
Boot Diagnostics (kernel, semnături, configurație, memorie, volum de boot); Hardware Information (UEFI, CPU, RAM, ACPI, GOP, dispozitive); Recovery Mode (imagine de recuperare independentă); Slot Manager; Boot Configuration; Firmware Settings; Boot Logs; Integrity Check; Safe Boot; Reboot / Shutdown; UEFI Shell / Chainload (instrumente EFI aprobate, conform politicilor).

**Instrumentele trebuie să funcționeze efectiv. Opțiunile neimplementate nu se afișează ca funcționale.** Operațiile periculoase cer confirmare și nu modifică discul intern fără acord explicit. Recovery funcționează și în mod text dacă interfața grafică e indisponibilă.

## 7. ARGUS BOOT MANAGER — DESIGN FINAL
Interfața reproduce fidel conceptul ARGUS aprobat. Identitate: negru profund, grafit, suprafețe metalice argintii, sticlă fumurie, reflexii delicate, accente roșii limitate.

Compoziție: fereastră principală centrală, elegantă, proporții precise; logo metalic ARGUS în stânga; opțiunile de boot în dreapta; header discret și footer cu scurtături. Glassmorphism: panouri cu transparență simulată sau compoziție alpha, gradienți fini, contururi curate, colțuri rafinate, umbre discrete, reflexii controlate.

Meniu principal: Start ARGUS; Recovery Mode; Boot Diagnostics; Hardware Info; Firmware Settings. Funcțiile suplimentare în ecrane secundare sau comenzi rapide.

Finisaj: fonturi proporționale antialias; spațiere tipografică precisă; pictograme vectoriale sau rasterizate antialias, nu caractere improvizate; butoane compacte și aliniate; margini uniforme; fără dungi repetate sau artefacte; fără flicker; fără bară de progres în meniul de selecție; scalare la rezoluții UEFI diferite; contrast, navigare și feedback clar; control complet din tastatură, mouse unde e fiabil.

Designul se realizează prin codul rendererului și resurse grafice separate, nu printr-o captură de ecran cu zone interactive false. Fidelitatea se evaluează prin capturi QEMU comparate cu referința aprobată, la aceeași rezoluție.

## 8. ARGUS BOOT ANIMATION — CINEMATIC EXPERIENCE
Complet separată de Boot Manager; pornește numai după alegerea și verificarea imaginii kernelului.

Obiectiv: o emblemă metalică ARGUS care prinde viață într-un mediu negru, cu profunzime, materialitate, lumină și mișcare fluidă. **Nu** un schelet de linii, nu o imagine statică translatată, nu un GIF, nu cercuri roșii, nu progres artificial.

Secvență: **I. Black Silence** (fundal negru, reflexii metalice foarte discrete) → **II. Circuit Awakening** (trasee electrice fine, variații naturale de intensitate) → **III. Metallic Formation** (emblema se dezvăluie ca material tridimensional prin straturi, umbre, reflexii, măști animate) → **IV. Eye Activation** (ochiul ARGUS capătă profunzime prin iris, reflexii, iluminare controlată; fără efecte orbitale) → **V. ARGUS Identity** (inscripția metalică, tranziție fluidă) → **VI. System Transition** (ultimele cadre transferate coerent către kernel, fără ecran negru).

Cerințe tehnice: animație calculată programatic în C sau Rust; renderer framebuffer; interpolare temporală bazată pe timp real; easing; compoziție alpha; măști geometrice și gradienți; reflexii metalice și iluminare procedurală; double buffering unde resursele permit; limitarea consumului CPU; adaptare la rezoluție; fără descărcare de resurse la boot; fără efecte care întârzie artificial pornirea; posibilitatea dezactivării animației pentru diagnosticare sau accesibilitate.

Sigla originală poate fi folosită ca resursă de material, dar mișcarea și efectele se implementează în cod. Nu se acceptă o imagine de fundal ca substitut pentru animație.

## 9. PERFORMANȚĂ ȘI STABILITATE
Minimizarea alocărilor, validarea tuturor datelor externe, evitarea operațiilor inutile. Rendererul folosește actualizare parțială unde se poate. Animația folosește timpi măsurați, nu presupuneri despre viteza CPU. Pornirea fără interfață grafică rămâne posibilă. Erorile se semnalează prin coduri și jurnale seriale. Fără bucle nesfârșite de restart. Comportamentul la oprire bruscă și firmware incompatibil se documentează și se testează.

## 10. TESTARE ȘI ACCEPTARE
Sistem automat de testare obligatoriu.
- **Bază:** compilare reproductibilă; executabil EFI valid; pornire QEMU/OVMF; detectare volum de boot; citire kernel ELF64; validarea segmentelor; pregătire BootInfo; ExitBootServices; handoff; confirmare serială emisă de kernel.
- **Negative:** kernel lipsă; ELF corupt; segment suprapus; kernel semnat incorect; digest invalid; configurație coruptă; metadate A/B invalide; slot candidat care nu confirmă pornirea; recovery indisponibil; lipsă GOP; hartă de memorie modificată; actualizare întreruptă; NVRAM indisponibil.
- **Securitate:** verificarea semnăturilor, revocarea cheilor, politici Secure Boot, anti-rollback, protecția manifestelor.
- **Hardware:** pornire de pe USB UEFI, apoi matrice documentată de platforme reale.
- **Vizuale:** capturi automate ale meniului și animației, comparație cu conceptul aprobat, absența artefactelor grafice.

O funcționalitate e marcată completă numai dacă implementarea și testele trec.

## 11. STRUCTURA PROIECTULUI
`argus-boot-core` (inițializare, memorie, ELF64, BootInfo, handoff) · `argus-boot-security` (semnături, manifeste, chei, politici) · `argus-boot-config` (configurații, intrări de boot) · `argus-boot-ab` (sloturi A/B, confirmare, rollback) · `argus-boot-recovery` (recuperare, instrumente) · `argus-boot-diagnostics` (diagnosticare, jurnale) · `argus-boot-renderer` (desenare, fonturi, pictograme, compoziție) · `argus-boot-manager` (interfață, navigare) · `argus-boot-animation` (efecte, secvență) · `argus-boot-protocol` (ABI, structuri) · `argus-boot-tests` (QEMU/OVMF, securitate).

Modulele au interfețe explicite și teste independente, acolo unde e posibil.

## 12. LIVRABILE OBLIGATORII
Cod sursă complet; configurații de build; dependențe documentate și versiunate; `BOOTX64.EFI` compilat; imagine de disc UEFI bootabilă; kernel de integrare ELF64; protocol BootInfo documentat; script de construire dintr-o comandă; script de rulare QEMU/OVMF; teste automate și rapoartele lor; jurnale seriale de boot; pachet de recovery; configurații A/B; documentația de securitate; instrucțiuni pentru test pe hardware real; resursele grafice ARGUS; meniul și animația implementate în cod.

**Nu este suficientă o arhivă care doar se compilează.** Funcționarea se dovedește prin execuție și teste reproductibile.

## 13. CRITERIUL DE FINALIZARE
Boot Foundation este complet numai când bootloaderul pornește repetabil pe platformele declarate, validează autenticitatea imaginilor, încarcă kernelul, transmite BootInfo, gestionează erorile, execută politicile de recovery și rollback, poate fi testat automat și oferă experiența grafică aprobată.

Funcționalitățile imposibil de testat în mediul curent nu se raportează drept validate. Nu se confundă finalizarea unui prototip cu maturitatea unui bootloader destinat utilizării reale.

**Ordinea implementării:** întâi fundația tehnică și securitatea, apoi configurarea, A/B, recovery și testele, iar la final rendererul, Boot Managerul și animația cinematică.

**Regulă fundamentală:** ARGUS este sistemul de operare. Boot Foundation este prima componentă a acestuia, nu produsul final și nu un proiect web.
