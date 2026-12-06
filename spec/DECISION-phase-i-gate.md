# Decizia proprietarului — poarta de acceptare a Fazei I

**Data:** 2026-12-06. **Decizie a proprietarului**, nu ipoteză de lucru a echipei.

## Decizia

**Faza I trece doar în QEMU deocamdată.** Fără imagine locală, fără stick USB, fără test pe X250 — până nu e gata tot sistemul.

## Ce contradicție închide

Contractul proprietarului (`spec/ARGUS-PHASE-I-BOOT.md`) cere la §10 „Hardware: pornire de pe USB UEFI, apoi matrice documentată de platforme reale" și la §12 „imagine de disc UEFI bootabilă" ca livrabile ale Fazei I.

Decizia de livrare din aceeași zi interzice orice imagine bootabilă până la finalizarea întregului sistem.

**Cele două se contraziceau direct.** Decizia de față stabilește care guvernează Faza I: regulile de livrare. Cerințele §10 și §12 **nu se retrag** — se **amână la faza finală**, când se produce și se testează pe hardware imaginea de instalare.

## Ce înseamnă concret

- **Poarta de acceptare a Fazei I** = QEMU + OVMF, cu log serial și capturi **comise în depozit**. Nimic nu se raportează ca funcțional fără ele.
- `tests/run-all.sh` devine criteriul: trebuie să ruleze **toate** suitele, inclusiv `ab-tests.sh`, `powercut-tests.sh`, `screens.sh` și `bootmenu.sh`, iar codul lui de ieșire este poarta. Azi nu le rulează pe toate.
- `docs/USB-FLASHING.md` și `tools/make-release.sh` rămân în depozit, **nefolosite**, pentru final.
- Rezoluția panoului X250 nu mai e necesară acum. Întrebarea se redeschide la testul pe hardware real.
- `artifacts/screens/` rămâne dovada vizuală; capturile la 1366×768 și 1920×1080 rămân valabile ca dovadă că scalarea funcționează, nu ca dovadă că merge pe laptopul proprietarului.

## Limita care trebuie spusă în fiecare raport

**QEMU/OVMF nu este firmware real.** Ce trece în QEMU nu dovedește că bootează pe un X250: memoria, maparea GOP, ordinea driverelor DXE și comportamentul `ExitBootServices` diferă. Până la testul pe hardware, formularea corectă este „dovedit în QEMU", niciodată „merge pe PC-ul proprietarului".

Această limită se declară în rapoarte, în plan și în orice document public. Nu se înlocuiește cu o promisiune.
