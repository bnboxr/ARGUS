#!/usr/bin/env bash
# Read-only audit; no configuration, services or boot files are modified.
set -u
export LC_ALL=C.UTF-8
ROOT="${1:-$(cd -- "$(dirname -- "$0")" && pwd)}"
if (( EUID == 0 )); then echo 'Run as the normal Plasma user, NOT sudo.'; exit 1; fi
if [[ ! -f "$ROOT/tools/upgrade-rev14.py" ]]; then echo "REV14 directory not found: $ROOT"; exit 1; fi
cd "$ROOT" || exit 1
section(){ printf '\n===== %s =====\n' "$*"; }
run(){ printf '\n$'; printf ' %q' "$@"; printf '\n'; "$@" 2>&1; local rc=$?; (( rc == 0 )) || echo "[exit $rc]"; return 0; }
config(){ printf '%s [%s] %s = ' "$1" "$2" "$3"; kreadconfig6 --file "$1" --group "$2" --key "$3" --default '(unset)' 2>&1; }
compare(){ local src="$1" dst="$2"; printf '%s -> %s\n' "$src" "$dst"; if [[ -e "$src" && -e "$dst" ]]; then if diff -qr -- "$src" "$dst"; then echo '[MATCH]'; else echo '[DIFFERENT or unreadable]'; fi; else echo '[MISSING or inaccessible]'; fi; }
section 'SESSION AND DISPLAY MANAGER'
run readlink -f /etc/systemd/system/display-manager.service
run systemctl show display-manager.service -p Id -p ActiveState -p FragmentPath
printf 'Session: %s\n' "${XDG_SESSION_TYPE:-unknown}"
section 'GRUB: current selector and files'
run sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
run sudo grub-script-check /boot/grub/grub.cfg
run sudo grep -nE '^[[:space:]]*(set|export)[[:space:]]+theme[[:space:]]*=|^[[:space:]]*export[[:space:]]+theme([[:space:]]|$)' /boot/grub/grub.cfg
run sudo diff -qr grub/obsidian-os-v30-GRUB-SLIM/grub/obsidian-black-grub-30 /boot/grub/themes/obsidian-black-grub-30
run sudo python3 tools/grub_console.py inspect
run sudo cat /boot/grub/themes/obsidian-black-grub-30/theme.txt
section 'PLYMOUTH: actual boot and installed assets'
run sudo plymouth-set-default-theme
printf 'Boot flags: '; tr ' ' '\n' </proc/cmdline | grep -E '^(quiet|splash|nosplash|plymouth[^ ]*|nomodeset)$' | paste -sd ' ' -; echo
run sudo diff -qr assets/plymouth/obsidian-forge-30 /usr/share/plymouth/themes/obsidian-forge-30
initrd="/boot/initrd.img-$(uname -r)"
printf 'Running kernel initrd: %s\n' "$initrd"
if command -v lsinitramfs >/dev/null; then
  sudo lsinitramfs "$initrd" | awk '/plymouth\/themes\/obsidian-forge-30\//{n++; if (/\.plymouth$|\.script$|background\.png$|particle-00\.png$|particle-80\.png$|orbit-plate\.png$|orbit-00\.png$|orbit-63\.png$/) print} END{print "ARGUS theme entries in initramfs:",n+0}'
fi
run sudo systemctl show plymouth-start.service -p ActiveState -p Result
section 'SDDM: effective theme, Qt version, installed assets'
run sudo python3 tools/boot.py inspect
run sudo python3 tools/boot.py verify
run sudo diff -qr assets/sddm/obsidian-forge-30 /usr/share/sddm/themes/obsidian-forge-30
for f in /usr/lib/sddm/sddm.conf.d/*.conf /etc/sddm.conf.d/*.conf /etc/sddm.conf; do
 [[ -f "$f" ]] || continue
 sudo awk '/^[[:space:]]*\[/{s=$0} s ~ /\[Theme\]/ && /^[[:space:]]*(Current|ThemeDir)[[:space:]]*=/ {print FILENAME ": " $0}' "$f"
done
section 'SDDM / DISPLAY MANAGER journal: selected themes and graphics errors'
sudo journalctl -b -u display-manager.service -u sddm.service -u plasmalogin.service --no-pager -o cat 2>&1 | grep -Ei 'theme|Main\.qml|greeter|Velvet|vaapi|vulkan|fallback|failed|error' | tail -65 || true
section 'LOCK SCREEN / AVATAR / SPLASH'
config kscreenlockerrc Greeter WallpaperPlugin
config plasmashellrc Shell ShellPackage
config kdeglobals KDE LookAndFeelPackage
config ksplashrc KSplash Theme
run kreadconfig6 --file kscreenlockerrc --group Greeter --group Wallpaper --group org.kde.image --group General --key Image
compare assets/lock/obsidian-lock-wallpaper.png "$HOME/.local/share/wallpapers/obsidian-forge-30/lock.png"
for f in "$HOME/.face" "$HOME/.face.icon" "/var/lib/AccountsService/icons/$USER"; do [[ -e "$f" ]] && run ls -ld "$f"; done
run busctl --system get-property org.freedesktop.Accounts "/org/freedesktop/Accounts/User$(id -u)" org.freedesktop.Accounts.User IconFile
compare assets/identity/avatar.png "$HOME/.face"
section 'PLASMA WALLPAPER / PANELS / PALETTE / DECORATION'
run python3 tools/velvet.py inspect
run python3 tools/panels_slim.py inspect
run python3 tools/desktop.py verify
for spec in 'plasmarc Theme name' 'kdeglobals General ColorScheme' 'kdeglobals Icons Theme' 'kdeglobals KDE widgetStyle' 'kwinrc org.kde.kdecoration2 theme' 'kwinrc org.kde.kdecoration2 library'; do read -r f g k <<<"$spec"; config "$f" "$g" "$k"; done
compare assets/live-wallpaper/org.argus.velvet "$HOME/.local/share/plasma/wallpapers/org.argus.velvet"
compare assets/aurorae/ObsidianForge30 "$HOME/.local/share/aurorae/themes/ObsidianForge30"
section 'TERMINAL / BLUR / GPU PROFILE'
run readlink -f /usr/bin/x-terminal-emulator
run x-terminal-emulator --version
run python3 terminal/integrate.py verify
run python3 tools/gpu_profile.py inspect
section 'PLASMA / LOCKER journal: rendering errors'
journalctl --user -b --no-pager -o cat 2>&1 | grep -Ei 'argus|velvet|kscreenlocker|lockscreen|wallpaper.*(error|fail)|qml.*(error|fail)|vulkan.*(error|fail)' | tail -75 || true
section 'END: visual playback and actual boot appearance are not established by this audit'

section "NEUTRAL PALETTE / LEGACY COLORS"
run python3 tools/neutral.py inspect --sddm
