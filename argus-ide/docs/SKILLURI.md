# Skillurile agenților

Fiecare agent de la masă are propriile skilluri. Un skill este o metodă de lucru scrisă în română, cu pași concreți. Agentul o primește la fiecare pas, împreună cu pagina din fișierul său.

## Alege skillurile unui agent

1. Selectează agentul la masă sau în **Listă**. Butonul **Skilluri** din dreapta arată ce folosește acum.
2. Apasă butonul. `●` marchează skillurile active. Apasă un rând ca să îl adaugi sau să îl scoți. Un agent are cel mult patru.
3. **Automat** revine la potrivirea după fișier, ținta agentului și obiectivul comun. Orice agent nou pornește așa.
4. **Dă aceleași skilluri tuturor agenților** copiază lista curentă la toată echipa.

Schimbarea se aplică de la pasul următor. Un pas în lucru al agentului este oprit și reluat cu noua listă, la fel ca la schimbarea țintei. Alegerea se păstrează după închiderea IDE-ului.

## Skilluri incluse

| Skill | Se potrivește automat pentru |
|---|---|
| Rust sigur, C și C++ nativ, Python clar, Web accesibil, Date și SQL, Configurare exactă, Documentație clară | tipul fișierului |
| Teste utile, Depanare metodică, Securitate, Performanță, Refactorizare, Contracte între module, Interfață lizibilă | cuvinte din cale, din ținta agentului sau din obiectiv |
| Construcție pas cu pas | cuvinte despre funcții noi, sau când niciun alt rol nu se potrivește |

Potrivirea automată alege unul pentru limbaj și cel mult două pentru rol. Textele sunt în [skills](../skills) și sunt incluse în executabil.

## Scrie skillul tău

- **Scrie un skill nou pentru acest agent** cere un rând de forma `Nume | ce trebuie să facă agentul de fiecare dată`.
- **Pornește de la un skill ARGUS și schimbă-l** copiază textul în proiect. Versiunea ta o înlocuiește pe cea inclusă la acel agent.

În ambele cazuri vezi fișierul înainte. El se scrie în `.argus/skills/<id>/SKILL.md` numai după **Aplică pe disc**, apoi este adăugat agentului. Îl poți modifica oricând în editor.

```text
---
name: Stilul casei
version: '1'
description: Reguli pentru modulul de plăți
forbid: ["println!("]
---
1. Sumele sunt numere întregi, în bani.
2. Fiecare eroare spune ce poate face utilizatorul.
```

`forbid` este opțional și acceptă cel mult opt texte. O modificare care adaugă un astfel de text este refuzată, iar agentul primește motivul și încearcă altfel. Aparițiile existente în fișier rămân permise.

## Limite și siguranță

- Un skill nu dă drepturi, fișiere sau unelte în plus. Modificările trec prin aceleași verificări și prin aprobarea ta.
- Skillurile din proiect nu sunt alese automat. La alegere vezi textul, iar versiunea este fixată prin SHA-256. Dacă fișierul se schimbă, pornirea sau pasul este refuzat până îl alegi din nou.
- Un fișier are maximum 32 KiB. Skillurile unui agent au împreună maximum 12 KiB. Textele lungi lasă mai puțin loc modelului. Dacă fereastra modelului nu ajunge, agentul continuă doar cu textele din `forbid`, iar jurnalul spune asta.
- **Jurnal** arată ID-ul, versiunea și amprenta trimise la fiecare pas. **Diagnostic** arată în câți pași agentul a declarat că a aplicat un skill. Este declarația modelului, nu o dovadă. Calitatea depinde de modelul local folosit.

[Implementare](../src/team/skills.rs) · [Teste](../src/team/skills_tests.rs) · [Echipă](ECHIPA.md)
