#!/usr/bin/env python3
"""Read-only, two samples of process CPU and resident memory; no GPU load invented."""
from pathlib import Path
import os,time
TARGETS={'argus-glass','plasmashell','kwin_wayland','sddm-greeter-qt','kscreenlocker_'}
def sample():
 rows={}
 for p in Path('/proc').glob('[0-9]*'):
  try:
   stat=(p/'stat').read_text();name=stat[stat.index('(')+1:stat.rindex(')')];f=stat[stat.rindex(')')+2:].split()
   if name not in TARGETS:continue
   rows[int(p.name)]=(name,int(f[11])+int(f[12]),int(f[19]),int(f[21])*os.sysconf('SC_PAGE_SIZE'))
  except (OSError,ValueError,IndexError):pass
 return rows
start=sample();t=time.monotonic();time.sleep(1);end=sample();elapsed=time.monotonic()-t;hz=os.sysconf('SC_CLK_TCK')
print('ARGUS PERFORMANCE / sample ~1 s; CPU 100% = one logical core')
for pid,(name,ticks,born,rss) in sorted(end.items()):
 prev=start.get(pid);cpu=f'{100*(ticks-prev[1])/hz/elapsed:.1f}%' if prev and prev[2]==born else 'N/A'
 print(f'{name:18} PID {pid:7} CPU {cpu:>8} RSS {rss/1048576:.1f} MiB')
for f in Path('/sys/class/drm').glob('card*/device/gpu_busy_percent'):
 try:print(f'{f.parent}: GPU busy {f.read_text().strip()}%')
 except OSError:pass
if not list(Path('/sys/class/drm').glob('card*/device/gpu_busy_percent')):print('GPU busy: N/A (driver does not expose gpu_busy_percent); no FPS or GPU estimate inferred.')
