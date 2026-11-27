"""Post-process generated Aurorae shell. Never modify the Qt/Kvantum client background."""
from pathlib import Path
import xml.etree.ElementTree as ET
NS='{http://www.w3.org/2000/svg}'

def apply(au):
    rc=au/'ObsidianForge30rc'; t=rc.read_text()
    for a,b in [('BorderLeft=2','BorderLeft=8'),('BorderRight=2','BorderRight=8'),('BorderBottom=2','BorderBottom=8'),('TitleEdgeLeft=14','TitleEdgeLeft=11'),('TitleEdgeRight=12','TitleEdgeRight=9'),('ButtonSpacing=3','ButtonSpacing=0')]:t=t.replace(a,b)
    rc.write_text(t)
    ET.register_namespace('','http://www.w3.org/2000/svg')
    f=au/'decoration.svg'; tree=ET.parse(f); root=tree.getroot()
    # Flat stretchable edges avoid repeating highlights under FrameSvg tiling.
    for group in root:
        gid=group.get('id','')
        if gid.startswith('decoration') and gid.endswith(('-left','-right')):
            for ch in group:
                if ch.get('fill')=='#060606' and ch.get('opacity')=='0':ch.set('opacity','1' if 'opaque' in gid else '0.55')
        if gid in ('decoration-center','decoration-inactive-center','decoration-opaque-center','decoration-opaque-inactive-center'):
            for ch in group:
                if ch.get('fill')=='#060606':ch.set('opacity','0')
        if gid.startswith('decoration') and gid.endswith(('-topleft','-topright','-bottomleft','-bottomright')):
            for ch in group:
                if ch.tag==NS+'path' and ch.get('stroke'):ch.set('stroke-width','1')
    tree.write(f,encoding='unicode')
    for name,outline in {'minimize':'M24 2H5L1 6V16L5 20H24','maximize':'M0 2H24 M0 20H24','restore':'M0 2H24 M0 20H24','close':'M0 2H19L23 6V16L19 20H0'}.items():
        file=au/(name+'.svg');tree=ET.parse(file);root=tree.getroot()
        for group in root:
            gid=group.get('id','')
            if not gid.endswith('-center') or gid.startswith('deactivated'):continue
            if any(ch.get('id')=='argus-capsule-'+gid for ch in group):continue
            edge='#555555' if 'inactive' in gid else '#9a9a9a'
            if gid.startswith(('hover','pressed')):edge='#c0c0c0' if 'inactive' not in gid else '#777777'
            group.insert(1,ET.Element(NS+'path',{'id':'argus-capsule-'+gid,'d':outline,'fill':'none','stroke':edge,'stroke-width':'0.8'}))
        tree.write(file,encoding='unicode')
