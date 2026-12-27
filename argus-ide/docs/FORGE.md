# Forge pe CPU

## Modelul de chat învață din exemplele tale

1. După un răspuns bun alege „Răspuns bun · păstrează-l ca exemplu”. Dacă răspunsul este greșit, alege „Corectează răspunsul” și scrie varianta ta. Exemplele rămân în proiect.
2. Alege „Forge · învață modelul din exemplele tale”. Antrenarea rulează pe procesor, separat de fereastră, și se poate opri.
3. Rezultatul este un adaptor LoRA mic, lângă modele. Modelul original nu se schimbă. Adaptorul este folosit numai după ce îl pornești tu și se poate opri oricând.

ARGUS ține deoparte o parte din exemple și arată dacă pierderea scade pe ele. Înainte de a păstra un adaptor, pune câteva întrebări obișnuite. Într-o probă reală cu 36 de exemple, modelul a preluat stilul cerut, dar alte răspunsuri au devenit mai slabe. Folosește câteva sute de exemple variate.

Din terminal: `./ARGUS --antreneaza exemple.jsonl director-nou --model model.gguf`. Opțiuni: `--ture`, `--fereastra`, `--rang`, `--straturi`, `--rata`.

## Predictorul de octeți

**Funcția disponibilă** antrenează un predictor de octeți `argus-byte-v1`. Acesta estimează octetul următor pornind de la cel precedent. Are 16.384 de parametri, optimizator Adam FP32 și 256 de pași cu loturi de 32 de perechi. Modelul de chat și selecția automată a GGUF-ului rămân separate. Nu devine niciodată automat modelul de chat.

## Pornire și verificare

1. Deschide în IDE un proiect cu un fișier JSONL salvat. Pentru o probă locală poți folosi [setul sintetic al testului de reluare](../core/tests/predictor.jsonl).
2. Folosește `Ctrl+Shift+P` și caută „Forge · antrenează predictorul de octeți pe CPU”. Confirmă fișierul. Verificarea inițială solicită cel puțin 128 MiB peste rezerva aplicației și 64 MiB pe disc.
3. Urmărește progresul cu „Forge · graficul ultimei antrenări CPU”. „Sarcini locale” arată încercările, jurnalele, starea, verificarea exportului și reluarea.
4. După o oprire, alege același job. Reluarea verifică atât datele, cât și checkpointul. Pentru o sursă nouă pornește un job nou.

Fiecare linie are câmpurile `repository`, `license`, `split` și `text`. Include toate cele trei grupuri `train`, `validation` și `test`. Folosește surse distincte între grupuri, fără texte duplicate și cu cel puțin opt perechi de octeți pe grup. Limitele sunt 5.000.000 de octeți pentru input, 10.000 de linii și sub 131.072 de octeți pentru fiecare linie. Folosește numai date pentru care ai drepturi și verifică manual conținutul sensibil înainte de lansare.

## Ce se salvează

În starea locală a proiectului, `jobs.sqlite3` conține jobul, încercările și evenimentele. `jobs/<id>/predictor.bin` păstrează ponderile și starea optimizatorului. `progress.jsonl` reprezintă progresul încercării curente. În `jobs/<id>/<încercare>/` găsești `metrics.jsonl`, `log.txt` și `receipt.json`. Exporturile se află în `predictor/` sub această încercare.

Fiecare export include `model.safetensors`, `tokenizer.json`, `manifest.json` și variantele GGUF F16, Q8_0 și Q4_0. Motorul pentru predictor reîncarcă fișierele și calculează pierderea pe date separate. Marcajul `eligible` cere progres pe validare și absența unei regresii măsurate pe test. Se verifică amprentele fișierelor. Un fișier eligibil nu devine automat modelul de chat.

## Rezultatul verificării

[Datele probei CPU](probe/FORGE_CPU.json) provin din testul determinist care compară reluarea de la pasul 32 și rularea continuă. Un al doilea test redeschide SQLite, recuperează înregistrarea rămasă în curs și finalizează același job la pasul 256. Ponderile de test nu sunt livrate. Rezultatele pe șiruri repetitive sintetice validează mecanismul de antrenare și reluare. Nu estimează capacitatea unui asistent de a programa.

