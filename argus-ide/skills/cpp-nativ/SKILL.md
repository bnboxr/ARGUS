---
name: C și C++ nativ
version: '1'
description: Durata de viață a memoriei, limite și ABI stabil.
forbid: ["gets(", "strcpy(", "strcat(", "sprintf("]
---
1. Pentru fiecare pointer din pagină stabilește cine îl deține și cine îl eliberează. Păstrează aceeași regulă după modificare.
2. Preferă obiecte RAII, unique_ptr și containere standard în locul perechilor new și delete.
3. Verifică lungimea înainte de orice copiere sau indexare. Atenție la adunări de dimensiuni care pot depăși tipul.
4. Funcțiile extern "C" nu lasă excepții să iasă. Păstrează ordinea și tipul parametrilor lor.
5. Tratează codul de eroare al fiecărui apel de sistem sau de bibliotecă.
6. În note scrie ce resursă ai urmărit de la creare până la eliberare.
