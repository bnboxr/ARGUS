# ARGUS — SPECIFICAȚIA SISTEMULUI DE OPERARE

> Source of truth: text provided verbatim by the owner (business owner), 2026-11-08.
> This is a **development specification**, not a statement that any function is implemented.
> Any public claim derived from it must respect that distinction.

**IDENTITATE:** ARGUS este un sistem de operare universal, independent, modular, adaptiv, orientat către confidențialitate, securitate cibernetică, dezvoltare software, blockchain și suveranitate digitală. Conceput de la zero, cu bootloader, kernel, drivere, runtime, servicii și interfață grafică proprii, fără utilizarea kernelului Windows, Linux, macOS, Android sau iOS drept fundație. Principiul fundamental: controlul aparține utilizatorului.

## 1. FUNDAȚIE
Propriul bootloader UEFI, microkernel, management de memorie, scheduler, procese și threaduri, IPC, securitate bazată pe capabilități, drivere, filesystem, runtime, API-uri, compositor și servicii de sistem. Izolarea componentelor, dezvoltare modulară, compatibilitate hardware extinsă. Utilizarea standardelor, compilatoarelor și bibliotecilor auditate este permisă fără compromiterea independenței arhitecturale.

## 2. PRINCIPII
Privacy by Default, Security by Architecture, Independent by Design, Modular by Nature, User Ownership, Adaptive Computing. Fără telemetrie obligatorie, cont cloud obligatoriu, reclame integrate, urmărire comportamentală, colectare ascunsă de date sau activarea neautorizată a camerei, microfonului și locației. Serviciile inutile rămân inactive. Utilizatorul administrează aplicațiile, permisiunile, actualizările, datele, cheile și configurațiile.

## 3. BOOTLOADER
Pornire UEFI, încărcare ELF64, configurare de boot, identificare hardware inițială, memorie, ACPI, Device Tree, framebuffer, verificarea autenticității kernelului, Secure Boot, BootInfo, selectare kernel, sloturi A/B, rollback automat, recovery, diagnosticare, jurnalizare, verificarea integrității, actualizări sigure, predare control către kernel. Boot Manager cu meniu grafic propriu, instrumente și setări firmware. Animație separată, realizată programatic, fără progres artificial. Identitate vizuală glassmorphism.

## 4. KERNEL
Microkernel modular, servicii izolate, mecanisme controlate pentru funcțiile care necesită performanță ridicată. Memorie virtuală, paging, multitasking, procese, threaduri, întreruperi, temporizatoare, planificarea CPU, multicore, sincronizare, IPC, capabilități, protecția memoriei, izolare, controlul resurselor, tratarea erorilor, comunicare hardware. Arhitecturi vizate: x86-64, ARM64, RISC-V.

## 5. HARDWARE
Detectare automată prin UEFI, ACPI, PCIe, USB, I2C, SPI, Device Tree. Suport progresiv: CPU, RAM, chipseturi, GPU Intel/AMD/NVIDIA, SSD SATA/NVMe/M.2, eMMC, SD, USB-C, USB4, Thunderbolt, Ethernet, Wi-Fi, Bluetooth, WWAN, LTE/5G, touchscreen, touchpad, stylus, tastatură, mouse, audio, camere, senzori, biometrie, amprentă, autentificare facială, TPM, baterie, management energetic. HAL, Device Manager, Driver Matching, drivere generice și specifice, drivere izolate, firmware loader, bază de date hardware, actualizări de drivere. **Detectarea unui dispozitiv nu garantează compatibilitatea fără un driver funcțional.**

## 6. COMPATIBILITATE UNIVERSALĂ
Universal Runtime: aplicații native + acces la aplicații externe prin API-uri compatibile, traducerea apelurilor, emulare sau virtualizare izolată. Ecosisteme vizate: Linux, Windows, macOS, Android, iOS, Unix, WebAssembly. POSIX Compatibility, Windows Compatibility Layer, Linux Application Environment, Android Runtime, WebAssembly Runtime, Virtual Machine Engine. Compatibilitatea macOS/iOS respectă limitările tehnice și juridice. **Obiectivul este compatibilitate cât mai extinsă, nu garantarea executării tuturor aplicațiilor existente.**

## 7. CYBERSECURITY
Audit de securitate, cercetare, analiză de vulnerabilități, testare de penetrare autorizată, analiză de trafic, reverse engineering, debugging, fuzzing, digital forensics, analiză malware în sandbox, analiză binară, threat intelligence, IDS/IPS, firewall, VPN, DNS/TLS inspection, monitorizare rețea, analiză wireless, laboratoare virtuale izolate. Compatibilitate progresivă cu Wireshark, Nmap, Ghidra, radare2, GDB, LLDB. Catalog verificat, fără instalare/rulare obligatorie.

## 8. DEVELOPER PLATFORM
Terminal nativ avansat, shell, scripting, compilatoare, linkere, debuggere, profilere, IDE-uri, editoare, Git, containere, VM-uri, build systems, baze de date, SDK-uri, API-uri, CI/CD, automatizare. Limbaje vizate: Rust, C, C++, Assembly, Python, JavaScript, TypeScript, Go, Java, Kotlin, Swift, C#, .NET, Zig, Solidity, WebAssembly. Cross-compilation, testare automată, analiză de memorie, instrumente pentru kernel, drivere, aplicații, servicii, blockchain, cybersecurity.

## 9. BLOCKCHAIN
Dezvoltare Web3, smart contracts, portofele non-custodiale, semnarea tranzacțiilor, conectare la noduri, noduri locale la cerere, testneturi, indexare on-chain, analiză blockchain, aplicații descentralizate, hardware wallets. Blockchain nu este integrat obligatoriu în kernel și nu consumă resurse permanent.

## 10. SELF-BANK
Administrare autonomă a activelor digitale, portofelelor, cheilor publice/private și tranzacțiilor. Key vault criptat, hardware signing, multisignature, verificare destinatari, simularea tranzacțiilor unde este posibilă, istoric local criptat, backup securizat, recuperare controlată, politici de autorizare, protecție împotriva tranzacțiilor neautorizate. Cheile sensibile izolate de browser, terminal și laboratoarele de securitate. **Self-Bank nu reprezintă automat o bancă licențiată; serviciile financiare reglementate necesită autorizările aplicabile.**

## 11. PRIVACY CORE
Confidențialitate integrată în bootloader, kernel, IPC, drivere, rețea, stocare, aplicații, actualizări. Full-disk encryption, izolare procese, permisiuni granulare, control per aplicație, key vault, gestionarea secretelor, politici DNS, firewall, randomizare sigură a identificatorilor, jurnale locale controlabile, protecție anti-leak, sincronizare opțională end-to-end encrypted, backup criptat. Profile: Standard, Hardened, Research, Offline Vault. **Fără promisiuni imposibile de securitate absolută; protecțiile trebuie evaluate prin modele de amenințări și teste verificabile.**

## 12. ADAPTIVE ENGINE
Monitorizează CPU, GPU, RAM, stocare, temperatură, energie, latență, procese. Ajustează priorități, consum energetic, servicii inactive, sarcini de fundal, performanță I/O. Adaptare la PC, laptop, telefon, tabletă, server, dispozitive integrate. Optimizarea nu poate dezactiva neautorizat protecțiile de securitate sau compromite integritatea datelor.

## 13. FILESYSTEM
Subsistem propriu de fișiere și stocare: volume criptate, permisiuni, verificări de integritate, snapshots, recuperare, cote, backup, restaurare, montare sigură, izolare între aplicații. Compatibilitate cu formate externe prin drivere dedicate. Sistemul nativ de fișiere trebuie testat riguros pentru integritate și rezistență la întreruperi.

## 14. PACKAGE MANAGER
Instalare, dezinstalare, dependențe, actualizări, semnături digitale, verificarea provenienței, izolarea aplicațiilor, permisiuni, rollback, depozite de pachete, instalare la cerere. Compatibilitatea cu instrumente externe respectă licențele și cerințele tehnice. **Pachetele neverificate nu obțin privilegii ridicate implicit.**

## 15. DESKTOP & UI
Interfață nativă futuristă: fundaluri negre, grafit, glassmorphism, metal argintiu, accente roșii discrete, fonturi precise, animații fluide, performanță eficientă. Compositor, desktop, ferestre, file manager, terminal, configurări, monitor de resurse, administrarea aplicațiilor, notificări, instrumente de securitate. Adaptare la desktop, mobil, tabletă, TV și alte ecrane.

## 16. NETWORKING
Stack TCP/IP propriu sau implementări compatibile, IPv4/IPv6, Ethernet, Wi-Fi, WWAN, DNS, DHCP, TLS, firewall, VPN, monitorizare, politici per aplicație, izolare trafic, rețele virtuale, instrumente de diagnosticare. Fără comunicații externe neautorizate; conectivitate administrată prin permisiuni explicite.

## 17. SECURITY & UPDATES
Verified Boot, Secure Boot, autentificarea criptografică a kernelului, semnarea componentelor critice, actualizări atomice, sloturi A/B, rollback, protecție anti-rollback, recovery, audit, jurnalizare locală, testare automată. Utilizatorul controlează actualizările; sistemul avertizează când versiunile utilizate au vulnerabilități cunoscute.

## 18. SYSTEM PROFILES
ARGUS Personal, Developer, Cyber, Blockchain, Vault, Server, Mobile. Profile modulare ale aceluiași sistem, nu sisteme separate.

## 19. PERFORMANȚĂ
Pornire rapidă, consum redus în repaus, servicii activate la cerere, eficiență RAM, multicore, I/O asincron, minimizarea copierilor de date, izolarea serviciilor intensive, interfață fluidă, încărcare rapidă a aplicațiilor, benchmarkuri reproductibile. **Nu se promit cifre fără testare pe configurații hardware cunoscute.**

## 20. CRITERII DE FINALIZARE
Kernel stabil, procese funcționale, memorie protejată, drivere testate, aplicații native executabile, compatibilitate externă documentată, mecanisme de securitate validate, confidențialitate verificată, actualizări recuperabile, filesystem rezistent, administrare completă, performanță măsurabilă. Fiecare componentă este realizată numai după implementare, integrare și testare.

## 21. ORDINEA DE DEZVOLTARE
I. Boot Foundation · II. Kernel Foundation · III. Hardware & Storage · IV. Native Runtime · V. Privacy & Security · VI. Developer & Cyber · VII. Universal Compatibility · VIII. Blockchain & Self-Bank · IX. Adaptive Engine · X. Universal Platform. Unele activități pot avansa în paralel, în funcție de dependențe.

## 22. DECIZII ARHITECTURALE
Privacy este fundație, nu aplicație. Kernelul, IPC-ul, driverele, rețeaua și managerul de aplicații limitează accesul neautorizat prin proiectare. Compatibilitatea universală folosește straturi izolate, nu introducerea kernelurilor Windows/Linux/Android în nucleul ARGUS. Self-Bank rulează într-un mediu separat de aplicațiile obișnuite, terminal și laboratoarele cybersecurity. „Made from zero" înseamnă arhitectură fundamentală proprie, nu reinventarea algoritmilor criptografici și a standardelor deja auditate.

## 23. IDENTITATE
Independent, Universal, Private, Secure, Sovereign, Adaptive, Professional, Modular. Controlul utilizatorului asupra datelor, proceselor, cheilor, aplicațiilor și identității digitale.

## DECLARAȚIA ARGUS
ARGUS este conceput ca un sistem de operare independent, universal și orientat către suveranitate digitală, care combină securitatea modernă, dezvoltarea profesională, compatibilitatea aplicațiilor, infrastructura descentralizată și controlul personal al activelor digitale. Scopul său este să ofere performanță, confidențialitate, libertate și control fără încărcarea inutilă a sistemului. ARGUS trebuie să activeze numai componentele necesare, să protejeze utilizatorul implicit și să permită extinderea funcționalităților fără compromiterea fundației sale. **Aceasta reprezintă specificația de dezvoltare, nu o declarație că toate funcțiile au fost deja implementate.**
