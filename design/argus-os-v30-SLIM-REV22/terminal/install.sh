#!/usr/bin/env bash
set -euo pipefail
if (( EUID == 0 )); then echo 'Run as normal user, not root.' >&2; exit 1; fi
[[ ${1:-} == "" || ${1:-} == --no-default ]] || { echo "Unknown option" >&2; exit 2; }
src="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
prefix="$HOME/.local/opt/obsidian-argus-30"
find "$src/src" "$src/assets" -type f -exec touch {} +
touch "$src/CMakeLists.txt"
cmake -S "$src" -B "$src/build-control" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix"
cmake --build "$src/build-control" --parallel 2
# Keep the previous executable and matching color scheme; do not touch a running terminal's settings.
if [[ -x "$prefix/bin/argus-glass" ]]; then
  mkdir -p "$HOME/.local/state/obsidian-argus-integration"
  backup=$(mktemp -d "$HOME/.local/state/obsidian-argus-integration/binary-before-control.XXXXXXXX")
  cp -a "$prefix/bin" "$backup/"
  [[ ! -d "$prefix/share" ]] || cp -a "$prefix/share" "$backup/"
  echo "Previous ARGUS binary saved: $backup"
fi
cmake --install "$src/build-control"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$HOME/.local/bin" "$data/applications" "$data/icons/hicolor/scalable/apps"
install -m 0644 "$src/assets/argus-glass.svg" "$data/icons/hicolor/scalable/apps/obsidian-argus.svg"
launcher="$HOME/.local/bin/obsidian-terminal"
if [[ -e "$launcher" && ! -L "$launcher" ]]; then
  printf 'Existing launcher not replaced: %s\n' "$launcher" >&2
  launcher="$prefix/bin/argus-glass"
else
  ln -sfn "$prefix/bin/argus-glass" "$launcher"
fi
entry="$data/applications/obsidian-argus.desktop"
if [[ -f "$entry" ]]; then cp -a "$entry" "$entry.bak-$(date +%s)"; fi
cat > "$entry" <<DESKTOP
[Desktop Entry]
Name=ARGUS Terminal
Comment=Native BOXCUT Glass terminal — 55%
Exec="$prefix/bin/argus-glass"
TryExec=$prefix/bin/argus-glass
X-TerminalArgExec=-e
X-TerminalArgDir=--workdir=
X-TerminalArgTitle=--title=
X-TerminalArgHold=--hold
Icon=obsidian-argus
Type=Application
Terminal=false
Categories=System;TerminalEmulator;
StartupNotify=true
DESKTOP
if command -v kbuildsycoca6 >/dev/null; then kbuildsycoca6 >/dev/null 2>&1 || true; fi
if [[ ${1:-} != --no-default ]]; then python3 "$src/integrate.py" apply; fi
printf '\nInstalled: %s/bin/argus-glass\nLaunch directly from the KDE menu: ARGUS Terminal\n' "$prefix"
