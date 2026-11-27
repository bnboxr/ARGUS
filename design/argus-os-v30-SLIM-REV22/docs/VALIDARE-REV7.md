# REV7 QUAD / PARTICLE — validare

- `python -m unittest discover -s tests`: 59/59 passed (including static QUAD wiring, final logo pixels, no legacy bar, and simulated registered boot upgrade).
- `python -m unittest discover -s grub/obsidian-os-v30-GRUB-SLIM/tests`: 13/13 passed.
- Existing legacy tests that required the deleted progress bar were updated to assert progress-driven particle frames instead.
- Original GRUB, SDDM, Plasma, Aurorae, Kvantum, lock, wallpaper and icon assets were compared byte-for-byte with REV6 and are unchanged.
- New PNG frames and preview GIF generated offline. Last frame matches the original vector wordmark raster exactly.
- Qt6/QTermWidget development libraries and Plymouth daemon are unavailable here. C++ compilation, real PTY switching/drag, compositor blur, and live boot animation are unverified. No claim of runtime success is made.
