from pathlib import Path
from material import put, A
def svg(w,h,shapes,defs=''):
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs>{defs}</defs>{shapes}</svg>\n'
def colors():
    c='''[General]\nName=ARGUS SLIM 30\nColorScheme=ObsidianForge30\nshadeSortColumn=true\n\n[Colors:Window]\nBackgroundNormal=6,6,6\nBackgroundAlternate=20,20,20\nForegroundNormal=222,222,222\nForegroundInactive=125,125,125\nForegroundActive=242,242,242\nForegroundLink=185,185,185\nForegroundVisited=140,140,140\nForegroundNegative=199,199,199\nForegroundNeutral=174,174,174\nForegroundPositive=180,180,180\nDecorationFocus=170,170,170\nDecorationHover=210,210,210\n\n[Colors:View]\nBackgroundNormal=6,6,6\nBackgroundAlternate=20,20,20\nForegroundNormal=218,218,218\nForegroundInactive=132,132,132\nForegroundActive=240,240,240\nForegroundLink=177,177,177\nForegroundVisited=143,143,143\nForegroundNegative=185,185,185\nForegroundNeutral=170,170,170\nForegroundPositive=170,170,170\nDecorationFocus=170,170,170\nDecorationHover=208,208,208\n\n[Colors:Button]\nBackgroundNormal=32,32,32\nBackgroundAlternate=25,25,25\nForegroundNormal=220,220,220\nForegroundInactive=130,130,130\nForegroundActive=243,243,243\nForegroundLink=180,180,180\nForegroundVisited=160,160,160\nForegroundNegative=190,190,190\nForegroundNeutral=170,170,170\nForegroundPositive=175,175,175\nDecorationFocus=190,190,190\nDecorationHover=210,210,210\n\n[Colors:Selection]\nBackgroundNormal=54,54,54\nBackgroundAlternate=44,44,44\nForegroundNormal=238,238,238\nForegroundInactive=169,169,169\nForegroundActive=255,255,255\nForegroundLink=215,215,215\nForegroundVisited=199,199,199\nForegroundNegative=228,228,228\nForegroundNeutral=219,219,219\nForegroundPositive=220,220,220\nDecorationFocus=190,190,190\nDecorationHover=201,201,201\n\n[Colors:Tooltip]\nBackgroundNormal=22,22,22\nBackgroundAlternate=33,33,33\nForegroundNormal=229,229,229\nForegroundInactive=135,135,135\nForegroundActive=240,240,240\nForegroundLink=180,180,180\nForegroundVisited=156,156,156\nForegroundNegative=183,183,183\nForegroundNeutral=175,175,175\nForegroundPositive=177,177,177\nDecorationFocus=185,185,185\nDecorationHover=220,220,220\n\n[WM]\nactiveBackground=6,6,6\nactiveForeground=218,218,218\ninactiveBackground=6,6,6\ninactiveForeground=133,133,133\nactiveBlend=0,0,0\ninactiveBlend=0,0,0\n\n[KDE]\ncontrast=6\n\n[ColorEffects:Inactive]\nEnable=true\nChangeSelectionColor=true\nIntensityEffect=0\nColorEffect=0\nContrastEffect=0\n'''
    put('color-schemes/ObsidianForge30.colors',c)
    put('plasma/obsidian-forge-30/colors',c)

def icons():
    base='icons/ObsidianForge30'
    put(base+'/index.theme','''[Icon Theme]\nName=ARGUS SLIM 30\nComment=Neutral symbolic overrides + Breeze Dark fallback\nInherits=breeze-dark,breeze,hicolor\nDirectories=scalable/apps,scalable/places,scalable/actions,scalable/mimetypes\n\n[scalable/apps]\nSize=48\nType=Scalable\nMinSize=16\nMaxSize=256\n[scalable/places]\nSize=48\nType=Scalable\nMinSize=16\nMaxSize=256\n[scalable/actions]\nSize=48\nType=Scalable\nMinSize=16\nMaxSize=256\n[scalable/mimetypes]\nSize=48\nType=Scalable\nMinSize=16\nMaxSize=256\n''')
    folder=svg(48,48,'<path d="M5 12H21L25 17H43V38H5Z" fill="#303030" stroke="#a8a8a8" stroke-width="1.5"/><path d="M5 20H43" stroke="#707070"/>')
    terminal=svg(48,48,'<path d="M10 6H38L44 12V36L38 42H10L4 36V12Z" fill="#151515" stroke="#aaaaaa" stroke-width="1.5"/><path d="M13 19L20 24L13 29M23 30H35" fill="none" stroke="#d8d8d8" stroke-width="2"/>')
    for name in ['folder','folder-open','folder-downloads','folder-documents','folder-pictures','folder-music','folder-videos','user-home','user-desktop']:
        put(f'{base}/scalable/places/{name}.svg',folder)
    for name in ['konsole','utilities-terminal','org.kde.konsole','obsidian-argus']:
        put(f'{base}/scalable/apps/{name}.svg','<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 48 48"><path d="M10 6H38L44 12V36L38 42H10L4 36V12Z" fill="#090909" stroke="#bcbcbc" stroke-width="1.2"/><path d="M12 17L20 24L12 31M24 31H35" stroke="#e0e0e0" stroke-width="2" fill="none"/><path d="M32 11L35 8M36 11L39 8" stroke="#858585" fill="none"/></svg>' if name in ('obsidian-argus','utilities-terminal') else terminal)
    for name in ['dolphin','org.kde.dolphin','system-file-manager']:
        put(f'{base}/scalable/apps/{name}.svg',folder)
    for name in ['start-here-kde','obsidian-os']:
        put(f'{base}/scalable/apps/{name}.svg',svg(48,48,'<path d="M24 4L43 24L24 44L5 24Z" fill="#202020" stroke="#b0b0b0" stroke-width="2"/><path d="M24 12L34 24L24 36L14 24Z" fill="#606060"/>'))


    # Native KDE icon names, original line geometry, consistent 24-unit grid.
    glyphs={
        'go-previous':'M15 5L8 12L15 19','go-next':'M9 5L16 12L9 19','go-up':'M5 11L12 4L19 11M12 4V20',
        'view-refresh':'M20 8A8 8 0 1 0 20 16M20 3V9H14',
        'edit-copy':'M9 7H20V21H9ZM4 3H15V7M4 3V17H9',
        'edit-paste':'M8 4H5V21H19V4H16M8 2H16V6H8Z',
        'edit-find':'M15 15L21 21M17 10A7 7 0 1 1 3 10A7 7 0 0 1 17 10Z',
        'application-menu':'M4 6H20M4 12H20M4 18H20',
        'tab-new':'M3 6H15L19 10V20H3ZM8 13H14M11 10V16',
        'tab-close':'M6 6L18 18M18 6L6 18','window-close':'M6 6L18 18M18 6L6 18',
        'view-split-left-right':'M3 5H21V19H3ZM12 5V19','view-split-top-bottom':'M3 5H21V19H3ZM3 12H21',
        'view-list-details':'M4 5H7V8H4ZM11 6H21M4 11H7V14H4ZM11 12H21M4 17H7V20H4ZM11 18H21',
        'view-grid':'M3 3H10V10H3ZM14 3H21V10H14ZM3 14H10V21H3ZM14 14H21V21H14Z',
        'document-open':'M3 7H10L13 10H21L18 20H3Z',
        'configure':'M4 6H20M4 12H20M4 18H20M8 3V9M15 9V15M10 15V21',
    }
    for name,d in glyphs.items():
        put(f'{base}/scalable/actions/{name}.svg',svg(24,24,f'<path d="{d}" fill="none" stroke="#d0d0d0" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>'))
    put(f'{base}/scalable/mimetypes/text-plain.svg',svg(48,48,'<path d="M10 4H30L39 13V44H10Z" fill="#202020" stroke="#bcbcbc" stroke-width="1.4"/><path d="M30 4V13H39M16 22H33M16 28H33M16 34H28" stroke="#bcbcbc" fill="none"/>'))


if __name__=="__main__":
    colors(); icons()
    from argus_brand import generate
    generate()
