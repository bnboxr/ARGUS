# ARGUS 9.4 · Voce în română

## Prima utilizare

Încarcă un GGUF local sau așteaptă configurarea automată. Din chat, F4 deschide o singură replică, iar F7 inițiază un dialog pe rând. Așteaptă indicatorul „Te ascult”. Apasă F4 ca să închei mai devreme sau lasă o pauză de aproximativ 0,92 s. Dacă vrei să preiei cuvântul în timpul răspunsului, apasă „Întrerupe” sau F4. F9 pune în pauză citirea. Esc oprește vocea.

În conversația extinsă, deschisă prin clic pe A sau Ctrl+F7, poți citi ambele replici. Revino în editor ca să scrii. Există o comandă de export al conversației în paleta Ctrl+Shift+P. În modul cu mișcare redusă emblema rămâne fixă. Textul și comenzile sunt disponibile în continuare.

## Alegerea vocii

Deschide paleta Ctrl+Shift+P și alege „Alege vocea ARGUS”, sau apasă rândul „Voce” din Preferințe. După alegere, vocea spune o propoziție de probă. Alegerea se păstrează în `session.json`.

Bara de stare arată vocea folosită. Dacă scrie „Mihai” sau „eSpeak NG”, vocea naturală nu a putut porni.

## „Hey ARGUS” și întreruperea prin voce

„Hey ARGUS” este oprit la început, pentru că ține microfonul deschis. Îl pornești din paletă, cu „Comută ascultarea „Hey ARGUS””, sau din Preferințe. După ce spui „Hey ARGUS”, începe dialogul vocal. Poți pune întrebarea imediat, fără pauză.

În dialog, vorbește peste răspuns ca să îl întrerupi. Redarea se oprește după mai puțin de o secundă și ARGUS ascultă. ARGUS învață cum se aude vocea lui din difuzoare în microfon, ca să nu se întrerupă singur. În prima secundă a primului răspuns doar învață. Dacă difuzoarele sunt mult mai tari decât vocea ta, folosește căști, F4 sau butonul „Întrerupe”. Funcția se oprește din Preferințe.

Cât timp așteaptă, interfața arată că microfonul este deschis. Sunetul este analizat local, în memorie, iar cel mult ultima secundă este păstrată. Ascultarea se oprește când fereastra este ascunsă.

## Componente locale

| Componentă | Condiție |
|---|---|
| Captură și ieșire | Linux x86_64, ALSA prin `libasound.so.2`. Implicit se folosește dispozitivul `default`. Variabilele `ARGUS_MIC` și `ARGUS_OUTPUT` acceptă nume de dispozitive ALSA. |
| Recunoaștere | Whisper compilat în executabil. Limba este româna. Varianta implicită Small Q5 ocupă 190.085.487 octeți. `ARGUS_WHISPER=tiny` sau `ARGUS_WHISPER=base` selectează o variantă mai mică. |
| Voce naturală | Implicită. Supertonic 3 pe 8 biți, rulat pe procesor prin ONNX Runtime. Zece voci prestabilite, cinci feminine și cinci masculine, la 44,1 kHz. Citește textul direct și nu are nevoie de eSpeak NG. Arhiva are 128.774.318 octeți și ocupă 145 MB după despachetare. |
| ONNX Runtime | Versiunea 1.24.1 se descarcă automat, 8.115.952 octeți. Dacă descărcarea nu reușește, se folosește biblioteca instalată în sistem. |
| „Hey ARGUS” | Zipformer KWS 3,3M prin ONNX Runtime, licență Apache 2.0. Arhiva are 17.626.723 octeți. |
| Voce Mihai | Vocea clasică Piper, 63.201.294 octeți. Se alege din listă sau pornește automat dacă vocea naturală nu este disponibilă. Pentru pronunție folosește eSpeak NG, dacă este instalat. |
| Vocea sistemului | eSpeak NG, ultima rezervă. Sună robotic. `ARGUS_TTS=espeak` o alege direct, `ARGUS_TTS=mihai` sare peste vocea naturală. Dacă lipsesc toate motoarele, replica este disponibilă în scris. |
| Conversație | Model GGUF activ în IDE. Dacă lipsește, replica utilizatorului rămâne în istoric. Repetă întrebarea după încărcare pentru a obține un răspuns. |

Modelele vocale se descarcă doar la prima utilizare. Dacă arhivele sunt în directorul `resurse` de lângă program, se folosesc de acolo, fără rețea. Whisper și Mihai vin de pe Hugging Face, iar vocea naturală și ONNX Runtime din versiunile publicate pe GitHub. După descărcare, totul rulează fără rețea. Registrul `engine/speech-models.json` conține căile, reviziile, dimensiunile și amprentele SHA-256 din inventarul furnizat. Fiecare fișier este verificat înainte de folosire. Modelele și bibliotecile externe nu sunt împachetate în ZIP. Biblioteca ALSA este obligatorie la pornire. Pentru rulare fără rețea, pornește cu `--offline` și plasează fișierele cu numele de bază în `$XDG_STATE_HOME/argus-nativ/models/voice`, implicit `~/.local/state/argus-nativ/models/voice`. Pentru vocea naturală pune acolo cele două arhive descărcate, `sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2` și `onnxruntime-linux-x64-1.24.1.tgz`. ARGUS le despachetează singur. Alternativ setează `ARGUS_VOICE_DIR` la directorul dedicat.

## Date și limite

Sunetul capturat rămâne în memoria procesului. Fereastra de analiză este de 20 ms, cu preînregistrare în memorie de cel mult 280 ms. O replică este limitată la aproximativ 27 s. Lipsa vorbirii timp de 20 s închide ascultarea. Intervalul de dialog este de 15 minute de la activare sau ultima reactivare manuală. Schimbarea sesiunii, ascunderea asistentului sau minimizarea ferestrei opresc conversația vocală. Dacă o transcriere provizorie este deja vizibilă la oprire, este păstrată în conversația de origine ca incompletă. Nu este trimisă modelului.

Textul provizoriu se actualizează după primele două secunde de vorbire și depinde de viteza procesorului. Transcrierea finală înlocuiește textul provizoriu. Transcrierea pornește doar după oprirea redării. Cu întreruperea prin voce activă, microfonul rămâne deschis în timpul răspunsului numai pentru detectare. În dialog, întreruperea se face prin voce, din buton sau cu F4. Nu s-au verificat latența, precizia sau compatibilitatea cu dispozitivele calculatorului țintă.

`session.json` reține istoricul în text clar, inclusiv conținutul întrebărilor și contextul de cod. Directorul personal de stare este privat. Păstrează-l în siguranță când faci copii. Pentru descărcări sunt trimise doar cereri de obținere a fișierelor de model. Transcriptul este tratat ca întrebare și nu poate confirma operații în interfață.

## Continuarea implementării

- `src/sound.rs` gestionează dispozitivele, eșantioanele și analiza frecvențelor. Semnalul de redare este poziționat după întârzierea raportată de ALSA.
- `src/voice.rs` gestionează activarea, expirarea, transcrierile, pachetele de voce, identificatorii cererilor și măsurătorile locale. Propoziția următoare se sintetizează în timp ce se aude cea curentă.
- `src/ear.rs` recunoaște „Hey ARGUS” și vocea utilizatorului peste răspuns. Nu accesează dispozitive sau fișiere.
- `src/diction.rs` transformă textul scris în text de citit: numere cu acord de gen, date, unități, căi de fișiere, acronime și simboluri. Tot el stabilește pauza de după fiecare propoziție.
- `cpp/speech.cpp` implementează interfețele spre Whisper, ONNX Runtime și eSpeak NG. Antetele și licențele sunt în `engine/stt` și `engine/ort`.
- `particles/src/ambient.rs` aplică intensitatea, frecvențele și atacul silabelor asupra particulelor. `src/draw.rs` include ambele vederi.
- `src/demo.rs` rulează exclusiv la exportul de cadre. Dialogul demonstrativ este în engleză, cu vocile sintetice Flite SLT și RMS. Textul și momentele replicilor provin din scenariu. Mișcarea particulelor se calculează din eșantioanele `media/Dialog.pcm`. Demonstrația nu măsoară recunoașterea sau sinteza românească.

## Verificare

`ARGUS_VOICE_TEST=/cale/director cargo test local_voice -- --ignored --nocapture` descarcă pachetele, generează câte un WAV pentru fiecare voce și afișează timpii. Cu `ARGUS_OFFLINE=1` nu folosește rețeaua.

Pe un server cu 4 fire Xeon la 2,6 GHz, prima propoziție a fost gata în aproximativ 1 s, iar sinteza a durat cam jumătate din durata sunetului într-o compilare de dezvoltare. Whisper Turbo a transcris fără greșeli 7 din cele 10 voci, pe 4 texte de probă. Mihai a avut 5,4% cuvinte greșite, iar eSpeak NG 15,2%. Măsurătoarea arată inteligibilitatea, nu naturalețea.

Pentru „Hey ARGUS” s-au folosit voci sintetice: 18 din 20 de rostiri au fost recunoscute, respectiv 15 din 20 cu zgomot și ecou adăugat, fără alarme false în 7 minute de vorbire. Pentru întrerupere s-a simulat o cameră cu ecou, la trei volume: nicio întrerupere falsă din 90 de probe, iar vocea de peste răspuns a fost detectată în 46 din 60 de cazuri. Ratările apar mai ales când ecoul este mult mai tare decât omul. Microfonul, difuzoarele și vocile reale nu au fost verificate.

Probele se repetă cu `local_wake`, `local_overlap` și `local_devices`, marcate `ignored`, prin variabilele descrise în cod.

## Proveniență

Vocea naturală este [Supertonic 3](https://github.com/supertone-oss-archive/supertonic), în varianta INT8 publicată de [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx). Codul este MIT, iar greutățile au licența OpenRAIL-M. Aceasta permite folosirea comercială și interzice, între altele, imitarea unei persoane fără acord și prezentarea vocii sintetice ca voce umană reală. Dacă redistribui greutățile, include licența lor. Autorii au arhivat proiectul în 2026, deci păstrează o copie a arhivei. Vocile sunt prestabilite și ARGUS nu clonează voci.

Sursele Whisper 1.9.5 provin din arhiva proiectului, revizia `e4acdfdf214836d6ce5c7f8ac6b43b9912f361a1`. Antetul ONNX Runtime provine din Microsoft ONNX Runtime v1.21.0 cu licență MIT. Antetul eSpeak NG provine din eSpeak NG 1.52.0, sub GPL. Licența proiectului se află în rădăcina arhivei. Pentru utilizarea și redistribuirea greutăților consultă licențele lor, inclusiv [fișa vocii Mihai](https://huggingface.co/rhasspy/piper-voices/tree/5041a7a49ae5b3a0f30e6837769eb03fdbb231bd/ro/ro_RO/mihai/medium).
