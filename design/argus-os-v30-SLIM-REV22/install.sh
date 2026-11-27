#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
case "${1:-help}" in
  rev22-all)
    [[ ${2:-} == --apply && $EUID -ne 0 && -t 0 ]] || { echo 'Run interactively: bash install.sh rev22-all --apply'; exit 1; }
    sha256sum --quiet -c SHA256SUMS.txt
    bash install.sh rev21-all --apply
    bash install.sh rev22-finish --confirm
    ;;
  rev22-update)
    [[ ${2:-} == --apply && $EUID -ne 0 && -t 0 ]] || { echo 'Run interactively: bash install.sh rev22-update --apply'; exit 1; }
    sha256sum --quiet -c SHA256SUMS.txt
    sudo python3 tools/orbit_shell.py apply panel --confirm
    read -r -p 'Apply updated cosmetic lock overlay? [yes/N] ' answer
    [[ $answer == yes ]] || exit 1
    bash install.sh orbit-lock --confirm
    greeter=$(find /usr/lib -type f -name kscreenlocker_greet -print -quit)
    [[ -n $greeter ]] || { echo 'Lock testing binary missing; do not lock/logout.'; exit 1; }
    timeout 45s "$greeter" --testing || { [[ $? == 124 ]] || exit 1; }
    read -r -p 'Lock preview correct? [yes/N] ' answer
    [[ $answer == yes ]] || { echo 'Lock overlay not visually confirmed. Do not lock or logout.'; exit 1; }
    bash install.sh rev22-finish --confirm ;;
  rev22-finish)
    [[ ${2:-} == --confirm && $EUID -ne 0 && -t 0 ]] || { echo 'Run interactively: bash install.sh rev22-finish --confirm'; exit 1; }
    python3 tools/ember_transition.py apply --confirm
    read -r -p 'Arrange panel widgets (may briefly restart Plasma shell, not the session)? [yes/N] ' answer
    [[ $answer == yes ]] || { echo 'Panel arrangement not applied.'; exit 1; }
    python3 tools/ember_panel_order.py apply --confirm --allow-restart
    echo 'REV22 finish stages complete; validate opening/closing windows, panel order and Lock Screen before reboot.' ;;
  rev22-audit)
    bash install.sh rev21-audit
    python3 tools/ember_transition.py inspect
    python3 tools/ember_panel_order.py inspect ;;
  rev21-all)
    [[ ${2:-} == --apply && $EUID -ne 0 && -t 0 ]] || { echo 'Run interactively: bash install.sh rev21-all --apply'; exit 1; }
    sha256sum --quiet -c SHA256SUMS.txt
    bash install.sh rev19-all --apply
    bash install.sh preview-sddm --installed
    read -r -p 'Installed SDDM preview correct? [yes/N] ' answer
    [[ $answer == yes ]] || { echo 'Installed SDDM not confirmed. Do not reboot or logout.'; exit 1; }
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    x-terminal-emulator --version
    echo 'REV21 stages completed. Select ARGUS Orbit Ember in Window Decorations if not already selected; reboot only after saving your work.' ;;
  rev21) bash install.sh rev19 "${2:-}" ;;
  rev21-shell) bash install.sh rev19-shell "${2:-}" ;;
  rev21-boot) bash install.sh rev17-boot "${2:-}" ;;
  rev21-audit) LC_ALL=C.UTF-8 bash install.sh rev19-audit ;;
  rev20) bash install.sh rev19 "${2:-}" ;;
  rev20-shell) bash install.sh rev19-shell "${2:-}" ;;
  rev20-boot) bash install.sh rev17-boot "${2:-}" ;;
  rev20-all) bash install.sh rev19-all "${2:-}" ;;
  rev19)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev19 --apply'; exit 1; }
    bash install.sh rev18 --apply
    python3 tools/ember_cursor.py
    echo 'REV19 user stage complete.' ;;
  rev19-shell)
    [[ ${2:-} == --confirm && $EUID -ne 0 ]] || exit 1
    bash orbit-shell/install-native.sh --confirm --replace-existing
    sudo python3 tools/orbit_shell.py apply panel --confirm
    python3 tools/ember_nav.py activate --confirm
    echo 'Select ARGUS Orbit Ember in Window Decorations. Relogin only after testing SDDM and lock.' ;;
  rev19-boot) bash install.sh rev17-boot "${2:-}" ;;
  rev19-audit) bash audit-rev14.sh; python3 tools/measure_signature.py; sudo python3 tools/orbit_shell.py inspect panel || true; sudo python3 tools/orbit_shell.py inspect lock || true ;;
  rev19-all)
    [[ ${2:-} == --apply && $EUID -ne 0 && -t 0 ]] || { echo 'Run interactively: bash install.sh rev19-all --apply'; exit 1; }
    bash install.sh rev19 --apply
    bash install.sh rev19-shell --confirm
    echo 'Test the installed lock greeter after applying its cosmetic overlay; never enter your real password in testing mode.'
    read -r -p 'Apply lock overlay? [yes/N] ' answer
    [[ $answer == yes ]] && bash install.sh orbit-lock --confirm || { echo 'Lock overlay skipped or failed; inspect before logout.'; exit 1; }
    greeter=$(find /usr/lib -type f -name kscreenlocker_greet -print -quit)
    [[ -n $greeter ]] || { echo 'Lock testing binary missing'; exit 1; }
    timeout 45s "$greeter" --testing || { [[ $? == 124 ]] || exit 1; }
    read -r -p 'Lock preview correct? [yes/N] ' answer
    [[ $answer == yes ]] || exit 1
    bash install.sh preview-sddm
    read -r -p 'SDDM preview correct? [yes/N] ' answer
    [[ $answer == yes ]] || exit 1
    bash install.sh rev19-boot --confirm
    echo 'Test the installed SDDM before logout/reboot; do not ignore errors.' ;;
  rev18)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev18 --apply as normal user'; exit 1; }
    bash install.sh rev17 --apply
    python3 tools/ember_nav.py install
    echo 'REV18 installed. Enable navigation with rev18-panel --confirm; preview SDDM before boot update.' ;;
  rev18-panel)
    [[ ${2:-} == --confirm && $EUID -ne 0 ]] || exit 1
    python3 tools/ember_nav.py activate --confirm ;;
  rev18-shell) bash install.sh rev17-shell "${2:-}" ;;
  rev18-boot) bash install.sh rev17-boot "${2:-}" ;;
  rev17)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev17 --apply as normal user'; exit 1; }
    python3 tools/upgrade-rev17.py desktop
    bash terminal/install.sh
    bash terminal/register-system.sh --confirm
    python3 tools/upgrade-rev17.py desktop --apply
    python3 tools/ember_palette.py
    python3 tools/identity.py apply
    python3 tools/velvet.py desktop-live
    python3 tools/velvet.py lock-live --confirm
    if command -v qdbus6 >/dev/null; then qdbus6 org.kde.KWin /KWin reconfigure || true; fi
    echo 'EMBER user update installed. Native decoration and overlays: rev17-shell --confirm. Preview SDDM before rev17-boot.' ;;
  rev17-shell)
    [[ ${2:-} == --confirm && $EUID -ne 0 ]] || exit 1
    bash orbit-shell/install-native.sh --confirm
    sudo python3 tools/orbit_shell.py apply panel --confirm
    echo 'Select ARGUS Orbit Ember in Window Decorations; test before enabling lock overlay.' ;;
  rev17-boot)
    [[ ${2:-} == --confirm && $EUID -ne 0 ]] || { echo 'Preview SDDM first'; exit 1; }
    sudo python3 tools/upgrade-rev17.py grub
    sudo python3 tools/upgrade-rev17.py boot
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    sudo python3 tools/upgrade-rev17.py grub --apply
    sudo python3 tools/upgrade-rev17.py boot --apply
    sudo python3 tools/boot.py verify
    sudo python3 tools/grub_console.py apply
    python3 tools/ember_palette.py --sddm
    sudo python3 tools/gpu_profile.py sddm --confirm
    sudo grub-script-check /boot/grub/grub.cfg
    sudo update-initramfs -u -k all
    echo 'EMBER boot installed. Test installed SDDM before logout or reboot.' ;;
  rev16)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev16 --apply as normal user'; exit 1; }
    bash terminal/install.sh
    bash terminal/register-system.sh --confirm
    "$HOME/.local/opt/obsidian-argus-30/bin/argus-glass" --version
    echo 'REV16 Control Center installed; open a new ARGUS window. Boot and desktop unchanged.' ;;
  rev16-all)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev16-all --apply'; exit 1; }
    bash "$0" rev15 --apply
    echo 'REV16 complete user update. Select native decoration after preview; activate panel and lock separately.' ;;
  rev16-boot) bash "$0" rev15-boot "${2:-}" ;;
  rev15)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev15 --apply'; exit 1; }
    bash "$0" rev14 --apply
    bash orbit-shell/install-native.sh --confirm
    sudo python3 tools/orbit_shell.py inspect panel
    sudo python3 tools/orbit_shell.py inspect lock
    echo 'REV15 staged: preview SDDM, then apply boot if needed; activate native and shell overlays separately.' ;;
  rev15-boot) bash "$0" rev14-boot "${2:-}" ;;
  orbit-panel) [[ ${2:-} == --confirm ]] || exit 1; sudo python3 tools/orbit_shell.py apply panel --confirm ;;
  orbit-lock) [[ ${2:-} == --confirm ]] || exit 1; sudo python3 tools/orbit_shell.py apply lock --confirm ;;
  orbit-status) sudo python3 tools/orbit_shell.py inspect panel; sudo python3 tools/orbit_shell.py inspect lock ;;
  rev14)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev14 --apply as normal user'; exit 1; }
    python3 tools/upgrade-rev14.py desktop
    bash terminal/install.sh
    bash terminal/register-system.sh --confirm
    python3 tools/upgrade-rev14.py desktop --apply
    python3 tools/identity.py apply
    python3 tools/velvet.py desktop-live
    python3 tools/velvet.py lock-live --confirm
    python3 tools/gpu_profile.py user
    python3 tools/neutral.py apply
    if command -v qdbus6 >/dev/null; then qdbus6 org.kde.KWin /KWin reconfigure || echo 'KWin refresh deferred until next login'; fi
    echo 'REV14 user update complete. Preview SDDM before rev14-boot --confirm.' ;;
  rev14-boot)
    [[ ${2:-} == --confirm && $EUID -ne 0 ]] || { echo 'Preview SDDM first; then bash install.sh rev14-boot --confirm'; exit 1; }
    sudo python3 tools/upgrade-rev14.py grub
    sudo python3 tools/upgrade-rev14.py boot
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    sudo python3 tools/grub_console.py inspect
    sudo python3 tools/upgrade-rev14.py grub --apply
    sudo python3 tools/upgrade-rev14.py boot --apply
    sudo python3 tools/boot.py verify
    sudo python3 tools/grub_console.py apply
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    python3 tools/neutral.py apply --sddm
    sudo python3 tools/gpu_profile.py sddm --confirm
    sudo update-initramfs -u -k all
    echo 'REV14 boot updated. Test installed SDDM; do not reboot if any step failed.' ;;
  neutral) shift; python3 tools/neutral.py "$@" ;;
  audit-full) bash audit-rev14.sh; echo "===== REV15 ORBIT SHELL ====="; sudo python3 tools/orbit_shell.py inspect panel || true; sudo python3 tools/orbit_shell.py inspect lock || true; kreadconfig6 --file kwinrc --group org.kde.kdecoration2 --key library ;;
  rev13)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev13 --apply as normal user'; exit 1; }
    python3 tools/upgrade-rev13.py desktop
    bash terminal/install.sh
    bash terminal/register-system.sh --confirm
    python3 tools/upgrade-rev13.py desktop --apply
    if command -v qdbus6 >/dev/null; then qdbus6 org.kde.KWin /KWin reconfigure || echo 'KWin refresh deferred until next login'; fi
    echo 'REV13 user update complete. Preview SDDM before rev13-boot --confirm.' ;;
  rev13-boot)
    [[ ${2:-} == --confirm && $EUID -ne 0 ]] || { echo 'Preview SDDM first; then bash install.sh rev13-boot --confirm'; exit 1; }
    sudo python3 tools/upgrade-rev13.py grub
    sudo python3 tools/upgrade-rev13.py boot
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    sudo python3 tools/upgrade-rev13.py grub --apply
    sudo python3 tools/upgrade-rev13.py boot --apply
    sudo python3 tools/boot.py verify
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    sudo update-initramfs -u -k all
    echo 'REV13 boot assets upgraded. Check installed SDDM before logout; do not reboot if initramfs fails.' ;;

  rev12)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev12 --apply as normal user'; exit 1; }
    bash terminal/install.sh
    bash terminal/register-system.sh --confirm
    sudo python3 tools/upgrade-rev11.py grub --apply
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    echo 'REV12: dynamic split + compact GRUB. Launch a NEW ARGUS window.' ;;
  rev12-all)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev12-all --apply as normal user'; exit 1; }
    bash "$0" rev12 --apply
    python3 tools/upgrade-rev11.py desktop --apply
    python3 tools/identity.py apply
    python3 tools/velvet.py desktop-live
    python3 tools/velvet.py lock-live --confirm
    python3 tools/gpu_profile.py user
    echo 'REV12 user update complete. Preview SDDM; only then run final-boot --confirm.' ;;
  rev11)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev11 --apply as normal user'; exit 1; }
    # Only terminal and existing GRUB theme; no boot configuration or desktop changes.
    bash terminal/install.sh
    bash terminal/register-system.sh --confirm
    sudo python3 tools/upgrade-rev11.py grub --apply
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    echo 'REV12 terminal + GRUB complete. Open a NEW ARGUS window; no initramfs rebuild needed.' ;;
  identity)
    shift; python3 tools/identity.py "$@" ;;
  rev10)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo 'Use bash install.sh rev10 --apply as normal user'; exit 1; }
    python3 tools/identity.py apply
    python3 tools/velvet.py desktop-live
    python3 tools/velvet.py lock-live --confirm
    echo 'User cosmetic update complete; preview lock and SDDM before logout.' ;;
  rev10-boot)
    [[ ${2:-} == --confirm && $EUID -ne 0 ]] || { echo 'Preview SDDM first; then bash install.sh rev10-boot --confirm'; exit 1; }
    sudo python3 tools/upgrade-rev10.py boot --apply
    sudo python3 tools/boot.py verify
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    sudo update-initramfs -u -k all
    echo 'SDDM/Plymouth updated; check installed greeter before logout.' ;;
  terminal) bash terminal/install.sh ;;
  desktop)
    if [ "$EUID" -eq 0 ]; then echo 'Run desktop as your normal Plasma user, not sudo'; exit 1; fi
    python3 tools/panels_fixed.py inspect
    bash terminal/install.sh --no-default
    python3 tools/panel_glass.py inspect
    python3 tools/desktop.py check
    python3 tools/desktop.py apply
    python3 tools/desktop.py verify
    python3 terminal/integrate.py apply
    python3 tools/panel_glass.py apply
    python3 tools/lock.py apply
    python3 tools/lock.py verify
    echo 'Desktop and lock wallpaper selected. No panels added; log out/in before launching a new terminal.'
    ;;
  integrate-terminal) python3 terminal/integrate.py apply ;;
  verify-terminal) python3 terminal/integrate.py verify ;;
  preview-sddm) shift; python3 tools/gpu_profile.py preview "$@" ;;
  gpu) shift; python3 tools/gpu_profile.py "$@" ;;
  final)
    [[ ${2:-} == --apply && $EUID -ne 0 ]] || { echo "Use bash install.sh final --apply as normal user"; exit 1; }
    bash terminal/install.sh
    bash terminal/register-system.sh --confirm
    python3 tools/upgrade-rev9.py desktop --apply
    python3 tools/velvet.py desktop-live
    python3 tools/velvet.py lock-live --confirm
    python3 tools/gpu_profile.py user
    echo "User update complete. Preview SDDM, then run bash install.sh final-boot --confirm. Relogin only after checking SDDM." ;;
  final-boot)
    [[ ${2:-} == --confirm && $EUID -ne 0 ]] || { echo "Preview SDDM first; then bash install.sh final-boot --confirm"; exit 1; }
    sudo python3 tools/upgrade-rev10.py boot --apply
    sudo python3 tools/boot.py verify
    sudo python3 tools/gpu_profile.py sddm --confirm
    sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
    sudo grub-script-check /boot/grub/grub.cfg
    sudo update-initramfs -u -k all
    echo "SDDM/Plymouth updated. Test installed SDDM before logging out." ;;
  stage-grub) sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub25.py stage ;;
  stage-boot)
    sudo python3 tools/boot.py check
    sudo python3 tools/boot.py stage
    sudo python3 tools/boot.py verify
    ;;
  audit)
    python3 tools/audit.py
    python3 tools/panel_glass.py inspect
    ;;
  launch) python3 tools/desktop.py launch ;;
  panel-glass) python3 tools/panel_glass.py apply ;;
  panels) shift; python3 tools/panels_slim.py "$@" ;;
  velvet) shift; python3 tools/velvet.py "$@" ;;
  upgrade) shift; python3 tools/upgrade-rev10.py "$@" ;;
  *) printf '%s\n' 'bash install.sh rev18 --apply # EMBER reference layout' 'bash install.sh rev18-panel --confirm # add navigation and adjust panels' 'bash install.sh rev18-shell --confirm # native animated decoration' 'bash install.sh rev18-boot --confirm # only after SDDM preview' 'bash install.sh rev17 --apply # EMBER user update' 'bash install.sh rev17-shell --confirm # build Ember decoration and panel overlay' 'bash install.sh rev17-boot --confirm # after SDDM preview' 'bash install.sh rev16 --apply # Control Center only' 'bash install.sh rev16-all --apply # consolidated user update and native shell build' 'bash install.sh rev16-boot --confirm # after SDDM preview' 'bash install.sh rev15 --apply # complete REV14 + stage native orbit' 'bash install.sh orbit-panel --confirm # overlay dock/topbar' 'bash install.sh orbit-lock --confirm # overlay lock screen, test before locking' 'bash install.sh rev14 --apply # consolidated user update + neutral palette' 'bash install.sh rev14-boot --confirm # after SDDM preview, boot console and initramfs' 'bash install.sh audit-full # full read-only audit' 'bash install.sh neutral inspect --sddm # accent inspection' 'bash install.sh rev13 --apply # terminal and native shell reflections' 'bash install.sh rev13-boot --confirm # after SDDM preview; updates GRUB/Plymouth and rebuilds initramfs' 'bash install.sh rev12 --apply # dynamic split + compact GRUB' 'bash install.sh rev12-all --apply # consolidate existing REV9–11 desktop + identity + GPU + terminal + GRUB' 'bash install.sh rev10 --apply # REV9 cosmetic update' 'bash install.sh rev10-boot --confirm # after SDDM preview' 'bash install.sh identity inspect # check avatar/logout' 'bash install.sh final --apply # REV8 -> REV9 user update' 'bash install.sh final-boot --confirm # after SDDM preview' 'bash install.sh gpu probe # read-only decode probe' 'bash install.sh terminal     # build ARGUS and integrate as default' 'bash install.sh integrate-terminal # KDE/XDG and Dolphin action' 'bash install.sh verify-terminal # verify integration files' 'bash install.sh preview-sddm # test source theme without activation' 'bash install.sh stage-grub   # copy V30 GRUB assets, no activation' 'bash install.sh desktop      # user theme + lock wallpaper' 'bash install.sh stage-boot   # only Plymouth + SDDM resources' 'bash install.sh audit        # read-only live configuration' 'bash install.sh launch       # native ARGUS 55%' 'bash install.sh panel-glass  # apply only panel opacity' 'bash install.sh panels inspect # panel geometry + duplicate launcher plan' 'bash install.sh panels apply --confirm # apply live plan' 'bash install.sh upgrade desktop --apply # update tracked resources' 'bash install.sh velvet desktop-live # install + select animated background' 'bash install.sh velvet desktop-static # static fallback' 'bash install.sh velvet lock-live --confirm # live lock wallpaper after testing' ;;
esac
