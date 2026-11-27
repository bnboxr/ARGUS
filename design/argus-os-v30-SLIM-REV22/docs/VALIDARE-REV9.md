# REV9 validation

- 71 desktop/boot/terminal unit tests, 13 GRUB tests: PASS.
- ffprobe: 1366x768, Constrained Baseline, 64/1 fps, 512 frames, yuv420p. Video copied identically into Plasma and SDDM packages.
- Source review: KDE KWindowSystem v6.30.0 Wayland plugin supports the standardized background-effect manager, caches desired blur regions and installs on capability changes. ARGUS uses the public API, does not independently create another surface effect. Source: https://raw.githubusercontent.com/KDE/kwindowsystem/v6.30.0/src/platforms/wayland/windoweffects.cpp
- Qt 6.11.2 FFmpeg backend explicitly reads QT_FFMPEG_DECODING_HW_DEVICE_TYPES, where an unset variable means automatic and a set empty list means no hardware acceleration. Source: https://raw.githubusercontent.com/qt/qtmultimedia/v6.11.2/src/plugins/multimedia/ffmpeg/qffmpeghwaccel.cpp
- GPU test is a simulated unit test here; on target the installer runs the actual VA-API frame decode and chooses fallback accordingly. No changes to graphics drivers or global environment. User-session profile can affect other Qt Multimedia programs launched in Plasma.
- CMake configure attempted, blocked by missing Qt6 development package in this environment. New C++ binary not built or tested here. See test-rev9-cmake.log.
- Live SDDM/Plasma/lockscreen, hardware decoder path, KWin blur and shell geometry require real target validation. No claim of successful live rendering.
- No GRUB, Plymouth, Kvantum, client palette, terminal glass geometry or panel theme changes compared with REV8.
