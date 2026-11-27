# ARGUS REV21 EMBER — consolidare și finisaj

Actualizare pentru un sistem ARGUS V30 deja înregistrat (REV20 recomandată). Nu este un ISO și nu instalează Kali de la zero. Nu introduce aplicații noi. Din directorul extras, în sesiunea Plasma, utilizator normal:

    bash install.sh rev21-all --apply

Urmează confirmările interactive pentru lock și SDDM; nu introduce parola reală în mod test. Selectează ARGUS Orbit Ember în Window Decorations după previzualizare. Dacă topbarul nu are ordinea corectă, folosește Edit Panel: pe Plasma 6.7 API-ul poate raporta index -1, deci nu se forțează reordonarea. Dacă se oprește la o eroare, nu continua prin sudo sau forțare și nu reporni până nu verifici loginul și initramfs. Pentru aplicare pe etape: `rev21 --apply`, `rev21-shell --confirm`, `orbit-lock --confirm`, `preview-sddm`, `rev21-boot --confirm`, `preview-sddm --installed`. Audit: `bash install.sh rev21-audit`.

## Modificări concrete față de REV20
- GRUB: halou mai concentrat, selecție caldă cu umplere și reflexie antialiasată, resurse native 9-slice. Meniul și consola sunt statice; intrările de boot reale și kernelul rămân nemodificate.
- Plymouth: păstrează cele 81 cadre ale monogramei și progresul real, fără bară de progres. Sursa de progres este Plymouth, nu o estimare independentă.
- SDDM: card compact, câmpuri cu material gradient vizibil, reflexie retușată. Logica de autentificare și selectorul sesiunii rămân intacte. Verificarea finală testează și tema instalată.
- Terminal 0.6.5: split nou cu animație de 180 ms, anulată înainte de modificarea arborelui/drag. Meniurile și submeniurile primesc mască BOXCUT (efectul măștii depinde de platforma Qt). Funcțiile Control Center și preferințele rămân.
- KDecoration3: gradient cald în titlu și reflexii retușate, fără a desena peste client. SVG-urile de popup, tooltip și panouri primesc hotspoturi alb-portocalii; ID-urile și măștile păstrate. Lock și panouri păstrează suprapunerea cosmetică QML.
- Topbar: hover și selecție active retușate, migrare acceptă amprenta oficială REV20, refuză modificările străine. Paleta elimină accentele petrol din rolurile vizate și WM, păstrează fundalurile interioare ale ferestrelor/aplicațiilor. Video Velvet neschimbat, 1366x768/64 FPS/512 cadre.
- ZIP unificat, verificarea SHA256 înainte de instalare, apoi confirmare vizuală SDDM instalat și validare GRUB.

## Validare și limite
65 teste distincte țintite au trecut (52 desktop/terminal/boot/integrare, 13 GRUB); suita integrală a fost întreruptă de limita de execuție, nu este declarată trecută. Testele C++/QML sunt în principal verificări statice; SDK-ul Qt6/KF6/KDecoration3 și sesiunea Kali nu sunt disponibile aici. Randările din previews sunt offline, nu capturi reale. Nu s-au implementat animații geometrice personalizate de deschidere/închidere pentru toate aplicațiile, reordonare forțată Plasma sau înlocuirea UI de autentificare a KDE. Notificările folosesc resursele native Plasma retușate, nu o nouă interfață dedicată. Mesajele directe de firmware/kernel înainte de Plymouth nu pot folosi rama GRUB. Nu sunt garantate 64 FPS efectiv pe monitorul de 60 Hz sau fidelitate pixel cu pixel. Testarea pe hardware rămâne necesară.
