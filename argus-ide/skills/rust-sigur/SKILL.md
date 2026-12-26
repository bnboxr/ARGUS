---
name: Rust sigur
version: '1'
description: Cod Rust care compilează, cu erori tratate explicit.
forbid: ["todo!(", "unimplemented!("]
---
1. Citește semnăturile și tipurile din pagină înainte de a schimba ceva. Folosește doar nume pe care le vezi în pagină, în shared sau în project_excerpts.
2. Păstrează semnăturile publice. Dacă trebuie schimbate, spune asta în note și anunță colegul prin signal.
3. Întoarce erorile cu Result și operatorul ?. Nu introduce unwrap sau expect pe date venite din afara funcției.
4. Împrumută cu & înainte de a clona. Un clone nou are nevoie de un motiv în note.
5. Verifică limitele la indexare, conversiile as care pot trunchia și aritmetica fără semn care poate coborî sub zero.
6. Nu adăuga dependențe noi. În note scrie cazul-limită pe care l-ai verificat prin lectură.
