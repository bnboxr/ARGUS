# ARGUS V30 REV6 — verificare
- 51 teste desktop/terminal/boot simulate, 13 teste GRUB și 4 teste noi de branding: trecute.
- Geometrie comună wordmark ARGUS: SVG, raster, C++ generate din engine/argus_brand.py; Shapely necesar numai pentru regenerare și teste grafice noi.
- QML și C++: modificări vizate, compilare și randare live netestate în acest mediu.
- Identificatori interni, backupuri, configurarea de boot și GRUB V25 de recuperare păstrate.
- Upgrade direct de la REV5; nu este necesară restaurarea și nu se reaplică panourile deja migrate.
