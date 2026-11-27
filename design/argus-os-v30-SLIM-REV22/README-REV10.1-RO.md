# REV10.1 — remediere încărcare SDDM Qt 6
Main.qml din REV10 folosea importul QtQuick 2.15, care nu expune proprietatea palette a Item în Qt 6. Tema cădea în fallback. Importurile QtQuick și QtQuick.Layouts sunt acum fără versiune; paleta și layoutul rămân neschimbate. Documentație: https://doc.qt.io/qt-6/qml-qtquick-item.html#palette-prop

Extrage arhiva în Downloads. Directorul este argus-os-v30-SLIM-REV10 (aceeași revizie de instalare, hotfix 10.1). Testează `bash install.sh preview-sddm` fără parolă. NUMAI dacă apare tema ARGUS fără erori QML/fallback, rulează `bash install.sh rev10-boot --confirm`. Testează din nou tema instalată: `sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30`. Nu reporni SDDM și nu te deconecta înainte de un preview corect. Dacă ai aplicat deja REV10, updaterul acceptă starea înregistrată REV10; dacă nu, acceptă și REV9. Nu este nevoie de reinstalare desktop sau initramfs. Pentru restul pașilor vezi README-REV10-RO.md.

Testele automate sunt statice/simulate; mediul de generare nu are runtime SDDM/Qt6.11. Validarea live rămâne obligatorie.
