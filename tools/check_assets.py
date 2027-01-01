#!/usr/bin/env python3
"""T-ART-08 asset gate: white fringe, alpha, bbox margin, density size.
Usage: python3 tools/check_assets.py [dir] [--json]  exit 1 on errors."""
import sys, json, pathlib
from PIL import Image
root = pathlib.Path(sys.argv[1] if len(sys.argv)>1 and not sys.argv[1].startswith('-') else 'client/assets')
errors, warnings = [], []
for f in sorted(root.glob('*.png')):
    im = Image.open(f).convert('RGBA'); w,h = im.size; px = im.load()
    if im.getchannel('A').getextrema()[0]>=250: errors.append(f'{f.name}: no transparent pixels')
    bbox = im.getchannel('A').getbbox()
    if not bbox: errors.append(f'{f.name}: fully transparent'); continue
    fringe = semi = 0
    for y in range(h):
        for x in range(w):
            r,g,b,a = px[x,y]
            if 0 < a < 250:
                semi += 1
                if r>235 and g>235 and b>235: fringe += 1
    if fringe > max(8, semi*0.25): warnings.append(f'{f.name}: white fringe {fringe}/{semi} semi-transparent px')
    mx = min(bbox[0], w-bbox[2]); my = min(bbox[1], h-bbox[3])
    if mx==0 or my==0: warnings.append(f'{f.name}: content touches edge bbox={bbox} size={w}x{h}')
    if f.name.startswith('obj_') and (w,h)!=(192,192): warnings.append(f'{f.name}: obj density {w}x{h} != 192x192')
    if f.name.startswith('item_') and (w,h)!=(128,128): warnings.append(f'{f.name}: item density {w}x{h} != 128x128')
    if f.name.startswith('char') and h!=160: warnings.append(f'{f.name}: char height {h} != 160')
print(json.dumps({'files':len(list(root.glob("*.png"))),'errors':errors,'warnings':warnings},ensure_ascii=False,indent=1) if '--json' in sys.argv else
      f"checked {len(list(root.glob('*.png')))} png, {len(errors)} errors, {len(warnings)} warnings\n" + '\n'.join(errors+warnings))
sys.exit(1 if errors else 0)
