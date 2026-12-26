# Extensii native ARGUS · API 1

O extensie este un manifest JSON interpretat de Rust în procesul IDE-ului. Contractul este declarativ. Nu acceptă cod executabil, procese, acces liber la fișiere sau rețea. Importul de fragmente VSIX are un contract separat.

## Instalare și verificare

1. Deschide [igiena-rust.json](igiena-rust.json) din proiectul extras. Pentru alt proiect, copiază acolo acest manifest sau creează un manifest propriu, apoi salvează-l.
2. În editor folosește `Ctrl+Shift+P` și **Extensii native · instalează din fila JSON**. Citește permisiunile. Anularea este prima alegere. Confirmarea este legată de amprenta SHA-256 a datelor normalizate și de proiectul curent.
3. Deschide o sursă salvată și alege **Extensii native · gestiune și comenzi**. Comanda `verifica-marcaje` enumeră liniile cu `todo!()`. Comanda `expliciteaza-eroarea` oferă o diferență pentru o singură apariție a apelului `.unwrap()`. Revizuiește textul rezultat înainte de aplicare.
4. Folosește **Detalii** pentru a verifica întregul manifest aprobat. Poți dezactiva sau elimina extensia. O propunere reținută de la o extensie dezactivată, eliminată sau înlocuită nu poate fi aplicată.
5. Pentru actualizare, păstrează `id`, crește `version` și aprobă noul manifest. Un pachet dezactivat rămâne dezactivat după upgrade. Starea este locală în `extensions-v1.json`. Fișierele proiectului și setările editorului rămân intacte.

## Contract

| Operație | Drepturi necesare | Date |
|---|---|---|
| `check` | `read`, `diagnostics` | `find` literal. Afișează maximum 80 de linii și totalul găsit. |
| `replace` | `read`, `propose` | `find` unic și înlocuitorul `by`. Produce o propunere pentru fila curentă. |
| `before_agent` | `read`, `rules` | Verifică sursa înainte de pregătirea pasului echipei sau a unei propuneri de editare în Agent. |
| `before_patch` | `read`, `rules` | Controlează textul rezultat înainte de înregistrarea unei modificări propuse de agent. |
| `before_apply` | `read`, `rules` | Controlează fiecare fișier înaintea aplicării unui lot Echipă, Agent sau SDK. |

Manifestul declară `api` egal cu 1, `id`, `version` întreg pozitiv, `permissions`, apoi `commands` și/sau `rules`. Sunt acceptate exact permisiunile necesare. Numele de comenzi și identificatorii au 1–42 de caractere ASCII, litere, cifre, cratimă sau underscore. Descrierea are maximum 32 KiB. Un proiect poate avea 24 de extensii, fiecare cu 1–32 de operații.

O regulă include `id`, `stage`, `path` și exact una dintre condițiile `require` și `forbid`. Se caută un literal. În aceeași extensie, pentru același ID și moment, calea exactă are prioritate față de `*`. Regulile extensiilor diferite se cumulează. O regulă absentă nu produce o confirmare. Un refuz arată pachetul, versiunea, ID-ul regulii, momentul, amprenta și fișierul. Salvarea manuală în editor rămâne independentă de regulile agenților.

[Implementarea gazdei](../src/extensions.rs) · [Verificări de instalare, upgrade, refuz și revocare](../src/team/tests.rs)

