#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
[[ $EUID -ne 0 ]] || { echo 'Run as normal user'; exit 1; }
[[ ${1:-} == --confirm ]] || { echo 'Use --confirm to build and install native decoration (does not select it)'; exit 1; }
version=$(dpkg-query -W -f='${Version}' kwin-wayland)
[[ $version =~ (^|:)6\.7\. ]] || { echo "Unsupported KWin version: $version"; exit 1; }
cmake -S native -B build-rev19 -DCMAKE_BUILD_TYPE=Release
cmake --build build-rev19 -j2
plugin="$PWD/build-rev19/org.argus.ember.so"
test -f "$plugin"
if ldd "$plugin" | grep -F 'not found'; then echo 'Missing runtime library'; exit 1; fi
# Install into the same plugin directory as the existing Aurorae binary.
mapfile -t dirs < <(find /usr/lib -type f -name 'org.kde.kwin.aurorae.v2.so' -printf '%h\n' | sort -u)
[[ ${#dirs[@]} == 1 && ${dirs[0]} == */org.kde.kdecoration3 ]] || { echo 'Cannot identify KDecoration3 plugin path'; exit 1; }
dst="${dirs[0]}/org.argus.ember.so"
if [[ -e $dst || -L $dst ]]; then
  if ! cmp -s "$plugin" "$dst"; then
    [[ ${2:-} == --replace-existing && ! -L $dst && -f $dst && $(stat -c %u "$dst") == 0 ]] || { echo "Existing different plugin: $dst; explicit --replace-existing required"; exit 1; }
    backup=$(sudo mktemp -d /var/lib/argus-native-rev19.XXXXXX)
    sudo cp -p -- "$dst" "$backup/original.so"
    sudo cmp "$dst" "$backup/original.so"
    # Atomic replacement: the currently loaded library mapping remains valid until relogin.
    temp=$(sudo mktemp "${dirs[0]}/.argus-native.XXXXXX")
    sudo install -o root -g root -m 0755 "$plugin" "$temp"
    sudo cmp "$plugin" "$temp"
    sudo mv -T -- "$temp" "$dst"
    echo "Previous native decoration: $backup/original.so"
  fi
else
  sudo install -o root -g root -m 0755 "$plugin" "$dst"
fi
cmp "$plugin" "$dst"
echo 'Native decoration staged. Select ARGUS Orbit Ember in Window Decorations after preview. No live KWin configuration changed.'
