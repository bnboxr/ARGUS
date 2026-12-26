---
name: Python clar
version: '1'
description: Python lizibil, cu erori și resurse tratate corect.
forbid: ["except:", "eval(", "shell=True"]
---
1. Păstrează stilul fișierului, adică indentarea, numele și adnotările de tip existente.
2. Prinde doar excepțiile pe care le poți trata. Un except general ascunde defectele.
3. Deschide fișierele și conexiunile cu with. Precizează encoding utf-8 la text.
4. Nu folosi liste sau dicționare ca valori implicite ale parametrilor.
5. Folosește biblioteca standard înainte de a cere un pachet nou.
6. În note scrie ce se întâmplă pentru intrare goală și pentru None.
