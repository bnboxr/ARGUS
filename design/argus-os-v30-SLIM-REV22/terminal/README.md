# REV7 / QUAD

Version 0.5.3: opens a single terminal by default. Ctrl+Shift+D splits right; Ctrl+Shift+E splits down. Each tab supports up to four independently running shell panes. Click the grid button to open the split menu. Drag dividers; a 2x2 grid also has a diagonal center handle. Ctrl+Shift+W closes only the active pane after confirmation; remaining shells keep running. Ctrl+Shift+Q provides the optional QUAD preset or separates four panes into ordinary tabs. `--quad` is opt-in. Native Qt build and live drag must be tested on target system.

# ARGUS SLIM / ARGUS OS V30 REV6 (0.4.4)

Native Qt6/QTermWidget terminal; same 55% default smoked glass, no global window opacity. Existing geometry and ANSI colors unchanged. Run `bash install.sh terminal` from project root, as a regular user. No Konsole host.

- Right click terminal content or tab/rail: Copy, Paste (multiline confirmation), Find, copy working directory, save output, clear output with confirmation, new tab/window, close tab, settings (opacity, blur, reflection, font, history, scrollbar, cursor). Shift+F10 opens menu. Alt+right-click passes mouse events to terminal programs when not captured by the window manager. Existing shortcut Ctrl+Shift+T/W/C/V/M/F9/F10 kept.
- Preferences are stored through QSettings in `Obsidian/ArgusTerminal`; opacity defaults to 55 and can be reset from menu. Command-line overrides are session-local.
- `--workdir`, `--working-directory`, or a positional local directory; `-T`/`--title`; `--hold`/`--noclose`; `-e program args...` passes arguments directly. No shell-string concatenation. `--hold` applies to initial command only.
- KDE terminal selection, XDG terminal preferences, and Dolphin directory service action are installed for current user. `bash install.sh verify-terminal` checks them. Global shortcuts that point explicitly to Konsole must be changed through KDE settings. Dolphin embedded F4 is not replaced; external Shift+F4 and folder action are supported.
- Optional `bash terminal/register-system.sh --confirm` installs a root-owned binary and scheme for Debian alternatives, so it never points at a user-writable executable. Existing selection is backed up. Change via `sudo update-alternatives --config x-terminal-emulator`.

Qt and greeter live tests must be run on Kali. See root README.
