# ARGUS — bara de securitate (obligatorie pentru orice feature)

Proprietarul a cerut „fără vulnerabilități". Onest: **zero vulnerabilități nu se poate promite** pentru niciun compilator — §1 din arhitectură o spune explicit. Ce se poate și se **cere** este bara de mai jos, verificabilă, la fiecare livrare.

## 1. Limbajul
- Overflow/underflow **verificat implicit** la orice operație aritmetică întreagă. Variantele saturate/wrapping există doar dacă sunt cerute explicit în sursă.
- Nicio conversie implicită care pierde informație.
- Efectele sunt **declarate**; un apel nu poate cere un efect pe care apelantul nu-l are.

## 2. Compilatorul (input ostil)
- Niciun crash, panică necontrolată, buclă infinită sau epuizare de memorie pe input malformat. Orice eroare iese ca diagnostic `fișier:linie:coloană`.
- Fiecare feature are **teste negative**: programe invalide respinse cu eroarea așteptată, nu doar teste fericite.
- Parserul și checkerul se supun fuzzing-ului periodic (input aleator nu trebuie să producă altceva decât diagnostic sau compilare reușită).
- Aritmetica internă a compilatorului (offsets, dimensiuni, limite) nu are voie să depășească tăcut.

## 3. Codul generat
- Disciplină de stivă corectă la fiecare cale de ieșire, inclusiv la erori; aliniere respectată.
- Fără segmente simultan **scrivibile și executabile** (W^X), în orice profil.
- Nicio citire/scriere în afara limitelor cunoscute; imediatul și offset-urile verificate la emitere.
- Profilul raw nu conține instrucțiuni de syscall (verificat byte cu byte, nu prin inspecție vizuală).
- Buclele și reintrarea au o limită documentată și verificabilă — fără epuizare de stivă tăcută.

## 4. Dovada
- Fiecare afirmație de securitate are un test care o încearcă. Fără test, nu se raportează ca sigur.
- Ce e doar verificat structural se raportează separat de ce s-a executat efectiv.
- Audit independent și verificare formală pentru componente critice rămân etape viitoare (§8), nu promisiuni de azi.
