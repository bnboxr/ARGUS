# Randare și componente native

Aplicația Linux pornește dintr-un singur executabil. Rust gestionează documentele, echipa și interacțiunile. Componentele C++ primesc operațiile de desen prin apeluri locale cu ABI C. Codul lucrează cu biblioteci native. Interfața se desenează fără HTML, Slint, WebView, un server sau un proces grafic auxiliar al aplicației.

| Componentă | Responsabilitate |
|---|---|
| `core/src/document.rs` | Poziții UTF-8, editare și istoric în memorie |
| `core/src/schedule.rs` | Planificare, dependențe și limitele modificărilor |
| `core/src/geometry.rs`, `particles` | Trasee, simboluri și sigla reactivă |
| `core/include/argus_core.h`, `core/src/abi.rs` | Interfața C a bibliotecii Rust. Versiunea ABI este 1. |
| `src/render.rs` și `cpp/render/api.h` | Interfața de desen și durata de viață a datelor pentru fiecare cadru |
| `cpp/render/surface.cpp` | Desen în tamponul BGRA al apelantului, cu pasul liniei ales de acesta |
| `cpp/render/studio.cpp` și `src/team/studio.rs` | Proiecție oblică, masă cu unghi variabil, monitoare curbate și dreptunghiuri de selecție întoarse de același apel de desen |
| `cpp/render/liquid.cpp`, `panels.cpp`, `cpp/shaders.hpp` | Reflexii și curbe luminoase. Pe CPU se desenează straturi vectoriale. Pe GPU se calculează în shader distanța la margine și devierea câmpului luminos. |
| `cpp/render/routes.cpp` | Curbe între noduri și impulsuri direcționale |
| `cpp/render/shapes.cpp`, `pixels.cpp`, `text.cpp`, `pdf.cpp` | Primitive, imagini, fonturi și documente |
| `src/window.rs`, `cpp/canvas.cpp`, `cpp/gpu.hpp` | Fereastră X11, intrare și prezentare CPU sau GLX pe Linux |

Sticla este o interpretare procedurală monocromă. Se refractă câmpul de lumină generat în aplicație. Textul și codul rămân clare pe un strat separat. Conținutul celorlalte ferestre de pe desktop nu este citit. Biroul folosește o proiecție fixă și mod de apropiere, fără cameră liberă. Clădirile și obiectele din decor nu reprezintă servicii de sistem.

## Construirea și probarea componentelor pe Linux

Executabilul livrat conține deja componentele. Pentru a le verifica separat se pot construi biblioteci partajate din aceleași surse. Procedura de mai jos presupune că directorul de lucru este rădăcina proiectului și folosește utilitarele de compilare din Linux.

```sh
cargo build --locked --release -p argus-core
out=$(realpath "${CARGO_TARGET_DIR:-target}/release")
g++ -std=c++17 -O2 -Icore/include core/tests/native.cpp -L"$out" -largus_core -Wl,-rpath,"$out" -o "$out/verify-abi"
env -u DISPLAY "$out/verify-abi"
g++ -std=c++17 -O2 -shared -fPIC cpp/render/{surface,shapes,panels,liquid,studio,routes,text,pixels}.cpp -Wl,-l:libcairo.so.2 -Wl,-z,defs -o "$out/libargus_surface.so"
for name in surface office
do
  g++ -std=c++17 -O2 -Icore/include -Icpp/render "core/tests/$name.cpp" -L"$out" -largus_surface -largus_core -Wl,-rpath,"$out" -o "$out/verify-$name"
  env -u DISPLAY "$out/verify-$name"
done
```

Folosește Bash pentru expansiunea numelor dintre acolade. Apelantul deține tamponul pe întreaga durată a cadrului și îl păstrează aliniat, în format BGRA8 cu alfa premultiplicată. Păstrează fiecare obiect pe firul său. Testul de suprafață acoperă componentele grafice din comanda de mai sus. Modulul PDF se leagă separat în aplicația întreagă.

## Etapa Android

`argus-core` produce `rlib` și `cdylib`. Cele două biblioteci testate pe Linux nu se pot copia direct într-un APK. Pentru ARM64 trebuie recompilate cu uneltele platformei. Urmează integrarea ferestrei, a ciclului de viață, a tastaturii și a gesturilor, accesul la fișiere, microfonul și ieșirea audio. Mai trebuie un backend de calcul ARM, adaptarea operațiilor de terminal, a izolării și a redării video. Versiunea desktop continuă să ceară Linux x86_64 și X11. Niciun APK nu a fost construit sau testat.


## Scena echipei

`arg_round_table` primește unghiul în radiani și până la 24 de posturi. `arg_studio` păstrează intrarea cu unghi zero. Componenta Rust urmărește poziția, distanța de tragere și alinierea. Componenta C++ proiectează și dimensionează fiecare post pe elipsă în funcție de vecini, apoi desenează în ordinea adâncimii. Textul este așezat pe arce, cu o variantă mai economică pentru scări mici.

Opțiunea 8 păstrează în memorie fundalul și posturile inactive. Generarea, verificarea, citirea și prim-planul sunt desenate direct. Modificările de text, stare și selecție invalidează postul. La ieșirea din scenă `arg_studio_release` eliberează imaginile reținute pe firul curent. Efectul de sticlă și reflexiile mesei se calculează în aplicație. [Verificările componentei](../core/tests/office.cpp) acoperă selecția separată, rotația, modificarea textului, mișcarea redusă și recrearea după eliberare.
