#!/usr/bin/env python3
"""T-WEB-111 contact-transition evidence sheet (offline render,
NOT a device screenshot). Rasterises draw ops recorded from the
real web terrain functions on real core snapshots
(web/contact-sheet.mjs) into ONE sheet: every contact pair, one
labelled crop, automatic long straight-edge detection per crop.
Spec: docs/contact-transition-spec.md -- natural contacts must
not show an axis-aligned straight colour-step run > 2 tiles;
artificial contacts (floor/road/wall) are expected straight.
"""
import json, math, re, sys
from PIL import Image, ImageDraw, ImageFont

ops_path, out_path = sys.argv[1], sys.argv[2]
data = json.load(open(ops_path))
T, CW, CH = data['T'], data['CW'], data['CH']
W, H = CW * T, CH * T

def parse_color(s, alpha=1.0):
    s = s.strip()
    if s.startswith('#'):
        h = s[1:]
        if len(h) == 3: h = ''.join(c * 2 for c in h)
        r, g, b = int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)
        a = int(h[6:8], 16) / 255 if len(h) == 8 else 1.0
        return (r, g, b, int(255 * a * alpha))
    m = re.match(r'rgba?\(([^)]+)\)', s)
    if m:
        p = [float(x) for x in m.group(1).split(',')]
        a = p[3] if len(p) > 3 else 1.0
        return (int(p[0]), int(p[1]), int(p[2]), int(255 * a * alpha))
    return (255, 0, 255, 255)

def render(cell):
    img = Image.new('RGBA', (W, H), (0, 0, 0, 255))
    ox, oy = cell['ox'], cell['oy']
    for op in cell['ops']:
        layer = Image.new('RGBA', (W, H), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        col = parse_color(op['style'], op.get('alpha', 1.0))
        if op['k'] == 'rect':
            x, y, w, h = op['r']
            d.rectangle([x - ox, y - oy, x - ox + w, y - oy + h], fill=col)
        elif op['k'] == 'srect':
            x, y, w, h = op['r']
            d.rectangle([x - ox, y - oy, x - ox + w, y - oy + h],
                        outline=col, width=max(1, int(op.get('w', 1))))
        elif op['k'] == 'fill':
            for poly in op['path']:
                pts = [(x - ox, y - oy) for x, y in poly]
                if len(pts) >= 3: d.polygon(pts, fill=col)
        elif op['k'] == 'stroke':
            for poly in op['path']:
                pts = [(x - ox, y - oy) for x, y in poly]
                if len(pts) >= 2:
                    d.line(pts, fill=col, width=max(1, round(op.get('w', 1))))
        img = Image.alpha_composite(img, layer)
    return img.convert('RGB')

def longest_straight_run(img):
    """Longest axis-aligned colour-step run (px). A natural contact
    cut on the cell grid shows as a long perfectly straight step;
    a curved transition breaks the run every few px."""
    px = img.load(); w, h = img.size
    def step(a, b):
        return abs(a[0]-b[0]) + abs(a[1]-b[1]) + abs(a[2]-b[2]) > 60
    best = 0
    # vertical edges: edge at x (between x-1,x), run down y
    for x in range(2, w - 2):
        run = 0
        for y in range(h):
            if step(px[x-1, y], px[x, y]): run += 1; best = max(best, run)
            else: run = 0
    for y in range(2, h - 2):
        run = 0
        for x in range(w):
            if step(px[x, y-1], px[x, y]): run += 1; best = max(best, run)
            else: run = 0
    return best

cells = data['cells']
COLS = 5
LABEL_H = 64
rows = math.ceil(len(cells) / COLS)
sheet = Image.new('RGB', (COLS * W, rows * (H + LABEL_H) + 56), (46, 41, 36))
d = ImageDraw.Draw(sheet)
font = ImageFont.truetype('/usr/share/fonts/opentype/noto/NotoSerifCJK-Bold.ttc', 27)
small = ImageFont.truetype('/usr/share/fonts/opentype/noto/NotoSerifCJK-Bold.ttc', 20)
d.text((14, 10), '地形接觸面總表（離線渲染・非真機截圖）規格 docs/contact-transition-spec.md',
       font=font, fill=(243, 236, 225))
results = []
for i, cell in enumerate(cells):
    img = render(cell)
    run = longest_straight_run(img)
    tiles = run / T
    if cell['art']:
        verdict, ok = f'人工直邊{tiles:.1f}格', True
    else:
        ok = tiles <= 2.0
        verdict = f"{'通過' if ok else '未通過'} 直段{tiles:.1f}格"
    results.append((cell['label'], cell['map'], round(tiles, 2), ok, cell['art']))
    x0, y0 = (i % COLS) * W, 56 + (i // COLS) * (H + LABEL_H)
    sheet.paste(img, (x0, y0 + LABEL_H))
    d.rectangle([x0, y0, x0 + W - 1, y0 + LABEL_H - 1],
                fill=(107, 142, 99) if ok else (200, 90, 68))
    d.text((x0 + 8, y0 + 4), cell['label'], font=font, fill=(255, 248, 236))
    d.text((x0 + 8, y0 + 36), f"{verdict}・{cell.get('mech','')}", font=small,
           fill=(255, 248, 236))
sheet.save(out_path)
for r in results: print(r)
print('saved', out_path, sheet.size,
      'natural pass', sum(1 for r in results if not r[4] and r[3]),
      '/', sum(1 for r in results if not r[4]))
