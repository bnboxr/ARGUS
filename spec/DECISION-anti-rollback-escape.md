# Decizia proprietarului — ieșirea din blocajul de anti-rollback

**Data:** 2026-12-06. **Decizie a proprietarului**, nu ipoteză de lucru a echipei.

## Decizia: opțiunea 1 **plus** opțiunea 2

1. **Recovery cu K5 rămâne calea normală.** `\ARGUS\RECOVERY\` semnat cu K5, `security_version = 0`, exceptat de floor prin construcție, selectat automat când niciun slot nu trece floor-ul sau încercările. Din el: restaurare la o imagine ≥ floor, sau `op=SET_FLOOR` semnat cu K5.
2. **Autorizarea de downgrade semnată cu K1 este plasa de siguranță**, pentru configurația în care K5 a fost ștearsă la înrolare — decizia C din 2026-11-08, care este configurația implicită a mașinii proprietarului. Fără ea, „proprietarul și-a șters K5" devine „mașina proprietarului nu mai e recuperabilă".

Motivul pentru care K1 nu slăbește modelul: K1 este cheia `db` care semnează `BOOTX64.EFI`. Cine are K1 poate deja înlocui loader-ul și ignora pragul complet. A autoriza downgrade-uri cu K1 nu dă unui atacator nimic ce nu are deja.

## Ce se retrage din spec (contradicție de rezolvat)

- `boot-ab-v1.md` §8, direcția 1: „Aici nu există negociere și nu există «o singură dată»." — **se retrage parțial.** Admite exact o excepție numită: autorizarea de downgrade semnată cu K1, cu constrângerile de mai jos. Nu există alte excepții, nu există comutator de configurare, nu există „mod dezvoltator".
- `boot-trust-model-v1.md` §4: `op=SET_FLOOR` „permitted only with physical presence" — **formularea e prea puternică pentru Faza I.** ARGUS nu poate implementa prezență fizică reală pe un PC generic; un prompt pe ecran înseamnă „cineva la consolă". Se reformulează cinstit și se declară limita.

## Constrângeri obligatorii pentru autorizarea K1

- **Legată de trei valori:** `slot_generation`, `security_version`-ul țintă și un **nonce consumat o singură dată**. Fără ele este un token permanent, copiabil pe orice mașină — o singură scurgere coboară pragul pentru totdeauna, oriunde. Aceasta este diferența dintre o plasă de siguranță și o gaură.
- Fără legare de mașină, conform `boot-trust-model-v1.md` §3 — dar atunci nonce-ul consumat nu este opțional.
- Verificarea refolosește verifierul existent RSA-2048 PKCS#1 v1.5 / SHA-256. Loaderul **nu are azi cheia publică K1 compilată** — apare o a doua cale de verificare în cod `no_std` și un tip nou de artefact.
- Fiecare folosire se jurnalizează pe serial: cheia, `security_version` țintă, nonce-ul, slotul.

## Ce rămâne adevărat despre starea de azi

Pragul este un fișier pe ESP (`security.rs:81`), cu două copii și CRC32 — protecție împotriva coruperii, nu a falsificării. Decizia de azi este **cine are voie**, nu **dacă se poate**: un atacator cu acces la disc coboară pragul indiferent ce autorizare cerem. Câștigul de securitate real vine în Faza V, când pragul se mută în TPM NV.

Niciuna dintre cele două căi nu este deci o garanție împotriva unui atacator cu acces fizic la disc în Faza I. Sunt o garanție împotriva unui downgrade accidental sau naiv, și o cale de recuperare pentru proprietar.
