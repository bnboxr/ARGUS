# Etapa C — lista de atacuri pe verificarea de limite (de la securitate)

Sursa: auditul `5bd71f80` (security reviewer). Fiecare rând e un atac pe care verificarea la rulare a unei ferestre cu lungime de la încărcător trebuie să-l supraviețuiască, plus testul care îl dovedește. Toate se aplică variantei 1 (`MEMORY-C-OPTIONS.md`): index `u64`, lățime statică `WIDTH`, lungime la rulare `len`, verificare `i*WIDTH + WIDTH ≤ len`, eroare **74**, verificare **înaintea** accesului.

Oracolul comun: `test/device-harness.c` capătă un mod cu pagină întreagă RW la `dev_addr`, o lungime de fereastră ca parametru, jurnal de accese (offset, mărime, direcție) și eșec dacă un acces atinge offset ≥ lungime.

| # | Atacul | Testul |
|---|---|---|
| A1 | `offset + width` se revarsă; forma clasică `offset ≤ len − width` se învârte când `len < width` | `len 4`, `u64` la 0 → **74**, zero accese; repetă cu `len 7`; pozitiv alăturat: `offset = len − width` reușește, `len − width + 1` → 74 |
| A2 | Lungime uriașă sau negativă de la încărcător | `len = 2^64−1` → 74; `len` peste `span`-ul static → 74, niciun acces peste limită; comparație nesemnată pe lungime `u64` |
| A3 | Fereastră de lungime zero | `len 0`, citire la 0 → 74, `reads=0`; marginea: `len 1`, `u8` la 0 reușește, la 1 → 74 |
| A4 | Acces nealiniat sau întins peste pagina mapată | mâner nealiniat → 74, zero accese; fereastră de 8 octeți la capătul paginii, `u64` la offset 4 → 74, nu fault în afara paginii |
| A5 | Lungime schimbată după verificare (sau verificare hoistată la intrare) | verificarea e **per acces**; harness schimbă lungimea între accese → fiecare acces verificat față de lungimea curentă, zero accese în afară |
| A6 | Verificare lipsă pe calea de scriere | registru/scriere la offset 4, `len 4` → 74, `writes=0`, zero accese parțiale; pozitiv: `len 5` → scrierea are loc exact o dată |
| A7 | Verificare față de limita statică (`span`/`COUNT`) în loc de lungimea de la rulare | fereastră cu `len 4` la rulare, acces la 4 → 74 (static ar trece) |
| A8 | Verificarea adaugă un acces la dispozitiv (încalcă volatilitatea) | testele `ready/timeout/reread` existente păstrează `reads=1, writes=1` / `reads=16` / `reads=2` |
| A9 | Codul greșit (70/71/73 în loc de 74) sau trap | cazul care s-ar învârti (len 0, offset 0, width 8) → **74**, nu 70; adaugă `BOUNDS: 74` în `conformance/oracle.ts` și un caz `trap 74` (raw + Linux) |

## Ce a rămas nedovedit după etapa B (de închis odată cu C)

- Codurile 71/72/73 în profilul raw rulează doar sub `conformance/raw-harness.c`, care nu verifică callee-saved; stuburile sunt un singur emițător, dar bara cere test.
- Alinierea stivei nu e observată de niciun test (doar prin construcție).
- `test/raw-harness.c` nu poate exprima mâner 0 (`if (handle != 0)`).
- `sysenter` (`0f 34`) și `int 0x80` (`cd 80`) nu sunt scanate în imaginea raw, doar `0f 05`.
- Fuzz-ul nu are în semințe nici driverul A, nici B.
- `package.json` `test:all` omite `device-b-tests.ts`.
- `KNOWN-ISSUES.md` spune încă „R4 DESCHIS (critic)" — e reparat în `70c49bf`.
