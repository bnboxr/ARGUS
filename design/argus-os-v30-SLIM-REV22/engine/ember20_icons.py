"""Distinct native SVG folder icons, not window background changes."""
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]; D=ROOT/'assets/icons/ObsidianForge30/scalable/places'
MOTIFS={
'folder':'', 'folder-open':'<path d="M13 23H38L34 35H10Z"/>',
'folder-documents':'<path d="M18 23H32M18 27H32M18 31H28"/>',
'folder-downloads':'<path d="M25 21V31M20 27L25 32 30 27M18 35H32"/>',
'folder-music':'<path d="M22 31V22L32 20V29M22 31a3 2 0 1 1-3-2 3 2 0 0 1 3 2ZM32 29a3 2 0 1 1-3-2 3 2 0 0 1 3 2Z"/>',
'folder-pictures':'<rect x="16" y="21" width="19" height="13" rx="1"/><circle cx="30" cy="25" r="1.5"/><path d="M17 33L23 26 28 31 31 28 35 32"/>',
'folder-videos':'<path d="M21 21L33 27.5 21 34Z"/>',
'user-desktop':'<rect x="15" y="21" width="20" height="12" rx="1"/><path d="M25 33V36M20 36H30"/>',
'user-home':'<path d="M16 27L25 20 34 27M19 25V35H31V25M23 35V30H27V35"/>',
}
def build():
 for name,motif in MOTIFS.items():
  (D/(name+'.svg')).write_text('''<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 48 48"><defs><linearGradient id="body" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#482008"/><stop offset=".45" stop-color="#1c110a"/><stop offset="1" stop-color="#0b0908"/></linearGradient><linearGradient id="edge"><stop offset="0" stop-color="#a84607"/><stop offset=".25" stop-color="#ffb354"/><stop offset="1" stop-color="#b8570b"/></linearGradient></defs><path d="M5 13L8 10H20L25 15H40L43 18V36L40 39H8L5 36Z" fill="url(#body)" stroke="url(#edge)" stroke-width="1.4" stroke-linejoin="round"/><path d="M6 19H42" fill="none" stroke="#e16c16" stroke-width=".8"/><g fill="none" stroke="#ff9b36" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">'''+motif+'</g></svg>\n')
if __name__=='__main__':build()
