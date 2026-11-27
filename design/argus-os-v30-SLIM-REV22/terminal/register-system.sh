#!/usr/bin/env bash
# Optional Debian system-wide x-terminal-emulator, distinct from per-user KDE selection.
set -euo pipefail
if (( EUID == 0 )); then echo 'Run as normal user; sudo is requested for explicit system changes.' >&2; exit 1; fi
if [[ ${1:-} != --confirm ]]; then echo 'Usage: bash terminal/register-system.sh --confirm'; exit 2; fi
src="$HOME/.local/opt/obsidian-argus-30"
dest=/usr/local/lib/obsidian-argus-30
bin="$dest/bin/argus-glass"
[[ -x "$src/bin/argus-glass" && -f "$src/share/argus-glass/ArgusDark.colorscheme" ]] || { echo 'Install REV4 terminal first.' >&2; exit 1; }
# Refuse to replace symlinks or untrusted prefix directories. Do not register a user-writable executable as a system alternative.
for p in "$dest" "$dest/bin" "$dest/share" "$dest/share/argus-glass" "$bin" "$dest/share/argus-glass/ArgusDark.colorscheme"; do
  if [[ -L "$p" ]]; then echo "Unsafe symlink: $p" >&2; exit 1; fi
  if [[ -e "$p" ]]; then
    [[ $(stat -c '%u' "$p") == 0 ]] || { echo "Not root-owned: $p" >&2; exit 1; }
    mode=$(stat -c '%a' "$p"); (( (8#$mode & 022) == 0 )) || { echo "Writable by group/others: $p" >&2; exit 1; }
  fi
done
backup=$(mktemp "$HOME/.argus-alternative-before.XXXXXXXX")
update-alternatives --query x-terminal-emulator > "$backup" || { echo 'Could not determine existing terminal alternative; no system changes made.' >&2; exit 1; }
sudo install -d -o root -g root -m 0755 "$dest/bin" "$dest/share/argus-glass"
sudo install -o root -g root -m 0755 "$src/bin/argus-glass" "$bin"
sudo install -o root -g root -m 0644 "$src/share/argus-glass/ArgusDark.colorscheme" "$dest/share/argus-glass/ArgusDark.colorscheme"
# Debian alternative has a manual page slave; provide one for the compatible subset.
man=$(mktemp);trap 'rm -f "$man" "$man.gz"' EXIT
cat > "$man" <<'MAN'
.TH ARGUS-GLASS 1
.SH NAME
argus-glass \- native ARGUS terminal emulator
.SH SYNOPSIS
.B argus-glass
.RI [ --workdir " directory" ]
.RI [ -T " title" ]
.RI [ --hold ]
.RI [ -e " command arguments..." ]
.SH DESCRIPTION
Native Qt6 terminal with QTermWidget, a real shell, and user-configurable glass appearance.
MAN
gzip -c "$man" > "$man.gz"
sudo install -D -o root -g root -m 0644 "$man.gz" /usr/local/share/man/man1/obsidian-argus.1.gz
sudo update-alternatives --install /usr/bin/x-terminal-emulator x-terminal-emulator "$bin" 40 --slave /usr/share/man/man1/x-terminal-emulator.1.gz x-terminal-emulator.1.gz /usr/local/share/man/man1/obsidian-argus.1.gz
sudo update-alternatives --set x-terminal-emulator "$bin"
update-alternatives --query x-terminal-emulator
printf '\nPrevious alternatives configuration saved in %s\n' "$backup"
printf 'Restore the prior selection with sudo update-alternatives --config x-terminal-emulator (or --auto if previously automatic).\n'
