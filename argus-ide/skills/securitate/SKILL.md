---
name: Securitate
version: '1'
description: Intrări verificate, drepturi minime și fără secrete.
forbid: ["verify=False", "danger_accept_invalid_certs(true)", "chmod 777"]
---
1. Identifică datele care vin din afară, adică fișiere, rețea, argumente sau text de la model. Verifică-le la intrare.
2. Căile primite rămân în directorul permis. Refuză .., legăturile simbolice și căile absolute.
3. Nu construi comenzi sau interogări prin lipire de text.
4. La eroare refuză operația. Mesajul nu dezvăluie secrete sau căi personale.
5. Nu slăbi o verificare existentă ca să rezolvi altă problemă. Raportează conflictul în note.
6. În note scrie intrarea nesigură verificată și ce rămâne expus.
