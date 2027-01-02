#!/usr/bin/env python3
"""T-ART-08 asset gate: white fringe, alpha, bbox margin, density size.
T-ART-10: head-ratio (頭身比) measurement for char*/app_body_* idle sprites.

規格 2.5 頭身：畫布高 160、頭頂 y≈0、下巴/頸 y64、肩 y72、胯 y108、
腳底 y160，頭高 64±4。量測法 = 頸部收窄：逐列 alpha 寬度平滑（5 列
移動平均）後，取 y45-95 間寬度最小列為下巴/頸估計 y；落在 60-68
之外警告。只量 idle（canonical 姿勢；sleep/downed 等姿勢頭位本來不同）。

現行 8 角色 idle 量測基準（T-ART-10 子任務 B 記錄，頸部收窄法估計）：
  char0=64, char1=63, char2=79(鬍鬚干擾), char3=76,
  char4=85(機器人，豁免), char5=75, char6=83, char7=54(雙馬尾干擾)
  → 頭身比不一致屬實；新分層 app_body_* 一律對齊 y64。
  本腳本平滑 argmin 實測 char0/1/2/3/5 與上表完全一致
  (64/63/79/76/75)；char4=90、char6=90、char7=92 與上表不同
  （機器人/長髮/雙馬尾使頸部收窄點下移），警告集合一致：
  char2/3/5/6/7 超出 60-68，char4 豁免。

Usage: python3 tools/check_assets.py [dir] [--json]  exit 1 on errors.
--json 含 head_ratio: {檔名: {chin_y, head_h, ratio, ok[, exempt]}}。
"""
import sys, json, pathlib, re
from PIL import Image
root = pathlib.Path(sys.argv[1] if len(sys.argv)>1 and not sys.argv[1].startswith('-') else 'client/assets')
errors, warnings = [], []
head_ratio = {}

def measure_head(im, name):
    """頸部收窄法：回傳 (chin_y, head_h, ratio) 或 None。"""
    a = im.getchannel('A'); w, h = im.size
    widths = []
    for y in range(h):
        xs = [x for x in range(w) if a.getpixel((x, y)) > 30]
        widths.append(xs[-1] - xs[0] + 1 if xs else 0)
    smooth = [sum(widths[max(0, y-2):y+3]) / len(widths[max(0, y-2):y+3])
              for y in range(h)]
    lo, hi = 45, min(96, h)
    if hi <= lo: return None
    chin_y = min(range(lo, hi), key=lambda y: smooth[y])
    bbox = a.getbbox()
    head_h = chin_y - (bbox[1] if bbox else 0)
    ratio = round(h / head_h, 2) if head_h > 0 else None
    return chin_y, head_h, ratio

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
    # app_* 規格頭頂 y0/腳底 y160，上下貼邊是設計；只警告左右裁切。
    # hat/held none 是 1px alpha=1 佔位，豁免貼邊警告。
    if f.name.startswith('app_'):
        if mx==0 and '_none_' not in f.name:
            warnings.append(f'{f.name}: content touches side edge bbox={bbox} size={w}x{h}')
    elif mx==0 or my==0: warnings.append(f'{f.name}: content touches edge bbox={bbox} size={w}x{h}')
    if f.name.startswith('obj_') and (w,h)!=(192,192): warnings.append(f'{f.name}: obj density {w}x{h} != 192x192')
    if f.name.startswith('item_') and (w,h)!=(128,128): warnings.append(f'{f.name}: item density {w}x{h} != 128x128')
    if f.name.startswith('char') and h!=160: warnings.append(f'{f.name}: char height {h} != 160')
    if f.name.startswith('app_') and (w,h)!=(120,160): warnings.append(f'{f.name}: appearance canvas {w}x{h} != 120x160')
    # T-ART-10 頭身比：char[0-7]_idle 與 app_body_*_idle
    if re.fullmatch(r'char\d+_idle\.png', f.name) or \
       re.fullmatch(r'app_body_\w+_(front|side|back)_idle\.png', f.name):
        m = measure_head(im, f.name)
        if m:
            chin_y, head_h, ratio = m
            exempt = f.name.startswith('char4')  # 機器人豁免（基準 chin~85）
            ok = exempt or 60 <= chin_y <= 68
            entry = {'chin_y': chin_y, 'head_h': head_h, 'ratio': ratio, 'ok': ok}
            if exempt: entry['exempt'] = 'robot char4'
            head_ratio[f.name] = entry
            if not ok:
                warnings.append(f'{f.name}: head ratio chin_y={chin_y} outside 60-68 '
                                f'(head_h={head_h}, ratio={ratio}, spec 2.5 heads chin y64)')

if '--json' in sys.argv:
    print(json.dumps({'files': len(list(root.glob("*.png"))), 'errors': errors,
                      'warnings': warnings, 'head_ratio': head_ratio},
                     ensure_ascii=False, indent=1))
else:
    print(f"checked {len(list(root.glob('*.png')))} png, {len(errors)} errors, {len(warnings)} warnings")
    if head_ratio:
        print('head ratio (neck-narrowing chin_y, spec 60-68 / 2.5 heads):')
        for name in sorted(head_ratio):
            e = head_ratio[name]
            mark = 'exempt' if 'exempt' in e else ('ok' if e['ok'] else 'WARN')
            print(f"  {name}: chin_y={e['chin_y']} head_h={e['head_h']} ratio={e['ratio']} [{mark}]")
    print('\n'.join(errors + warnings))
sys.exit(1 if errors else 0)
