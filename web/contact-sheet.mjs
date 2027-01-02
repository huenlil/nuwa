// T-WEB-111 terrain contact-transition evidence sheet generator.
// Runs the REAL web terrain drawing functions (extracted verbatim
// from web/index.html) against REAL core snapshots under a
// recording canvas stub, emitting draw ops as JSON for
// tools/contact_sheet.py to rasterise into ONE contact sheet:
// every terrain contact pair, one labelled crop, plus automatic
// long straight-edge detection. Offline render, NOT a device
// screenshot. Harness assertions != visual pass (see
// docs/terrain-contact-matrix.md).
//
// Usage:
//   core web server snapshots: /tmp/snap-{plains,desert,snow,
//     river,coast,mountain,forest}.json (seed 7, 250, see matrix)
//   node web/contact-sheet.mjs > /tmp/contact-ops.json
//   python3 tools/contact_sheet.py /tmp/contact-ops.json \
//     ~/workspace/your_files/nuwa-contact-sheet-111.png
import fs from 'node:fs';

const html = fs.readFileSync(new URL('./index.html', import.meta.url), 'utf8');
function extract(name) {
  const i = html.indexOf('function ' + name + '(');
  if (i < 0) throw new Error('missing function ' + name);
  let depth = 0, j = html.indexOf('{', i);
  for (let k = j; k < html.length; k++) {
    if (html[k] === '{') depth++;
    else if (html[k] === '}' && --depth === 0) return html.slice(i, k + 1);
  }
  throw new Error('unbalanced ' + name);
}
const FNS = ['dualLayers','dualBaseCode','dualKernel','dualShapes','dualCodeAt','dualFieldAt','stampDualGrid','terrainAt','wallDoorAt','paveJunction','drawTerrainTile','floorAt','floorUnderlay','drawWall','drawDoor','drawThreshold','rr'];
const paveCol = html.match(/^const PAVE_COL=.*$/m)[0];
const dualLayersConst = html.slice(html.indexOf('const DUAL_LAYERS'), html.indexOf('function dualLayers'));
const code = paveCol + '\n' + dualLayersConst + '\n' + FNS.map(extract).join('\n');

// Recording canvas: ops in tile-pixel space (T px per tile).
let ops = [], path = [], cur = null;
const ctx = {
  fillStyle: '#000', strokeStyle: '#000', lineWidth: 1, globalAlpha: 1,
  lineCap: 'butt', font: '', textAlign: 'left',
  beginPath() { path = []; cur = null; },
  moveTo(x, y) { cur = [[x, y]]; path.push(cur); },
  lineTo(x, y) { if (!cur) this.moveTo(x, y); else cur.push([x, y]); },
  closePath() { if (cur && cur.length) cur.push(cur[0]); },
  rect(x, y, w, h) { cur = [[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]]; path.push(cur); },
  arc(x, y, r) { const p = []; for (let i = 0; i <= 16; i++) { const a = i / 16 * 6.283; p.push([x + r * Math.cos(a), y + r * Math.sin(a)]); } path.push(p); },
  ellipse(x, y, rx, ry) { const p = []; for (let i = 0; i <= 20; i++) { const a = i / 20 * 6.283; p.push([x + rx * Math.cos(a), y + ry * Math.sin(a)]); } path.push(p); },
  quadraticCurveTo(cx, cy, x, y) {
    const [x0, y0] = cur[cur.length - 1];
    for (let i = 1; i <= 8; i++) { const t = i / 8, u = 1 - t;
      cur.push([u * u * x0 + 2 * u * t * cx + t * t * x, u * u * y0 + 2 * u * t * cy + t * t * y]); }
  },
  fill() { ops.push({ k: 'fill', style: String(this.fillStyle), alpha: this.globalAlpha, path }); },
  stroke() { ops.push({ k: 'stroke', style: String(this.strokeStyle), alpha: this.globalAlpha, w: this.lineWidth, path }); },
  fillRect(x, y, w, h) { ops.push({ k: 'rect', style: String(this.fillStyle), alpha: this.globalAlpha, r: [x, y, w, h] }); },
  strokeRect(x, y, w, h) { ops.push({ k: 'srect', style: String(this.strokeStyle), alpha: this.globalAlpha, w: this.lineWidth, r: [x, y, w, h] }); },
  createLinearGradient() { const g = { stops: [], addColorStop(o, c) { g.stops.push([o, c]); } }; return g; },
  save() {}, restore() {}, clip() {}, translate() {}, rotate() {},
  setLineDash() {}, fillText() {}, drawImage() {},
};
// gradient styles stringify as [object Object]; patch fill/stroke to keep stops
for (const m of ['fill', 'stroke']) {
  const orig = ctx[m].bind(ctx);
  ctx[m] = function () {
    const st = m === 'fill' ? this.fillStyle : this.strokeStyle;
    if (st && typeof st === 'object') {
      const end = st.stops[st.stops.length - 1];
      if (m === 'fill') this.fillStyle = end ? end[1] : '#000'; else this.strokeStyle = end ? end[1] : '#000';
      orig(); if (m === 'fill') this.fillStyle = st; else this.strokeStyle = st;
    } else orig();
  };
}
const fillRectGrad = ctx.fillRect.bind(ctx);
ctx.fillRect = function (x, y, w, h) {
  if (this.fillStyle && typeof this.fillStyle === 'object') {
    const st = this.fillStyle, end = st.stops[st.stops.length - 1];
    this.fillStyle = end ? end[1] : '#000'; fillRectGrad(x, y, w, h); this.fillStyle = st;
  } else fillRectGrad(x, y, w, h);
};

const T = 24, CW = 14, CH = 10; // crop tiles, px per tile
let snap = null, _view = null;
const window = {};
let _dualShapes = null, _dualShapesWater = null; const TILE = 20;
eval(code + `
;globalThis.__draw = function(cx, cy, walls) {
  _view = { x0: cx - ${CW / 2}, y0: cy - ${CH / 2}, x1: cx + ${CW / 2}, y1: cy + ${CH / 2} };
  window._wallDoorSet = new Set((snap.objects || [])
    .filter(o => o.kind === 2 || o.kind === 8 || o.kind === 40)
    .map(o => o.x + ',' + o.y));
  stampDualGrid(ctx, _view.x0, _view.y0, _view.x1, _view.y1, T, 0, 0);
  for (let y = _view.y0; y <= _view.y1; y++)
    for (let x = _view.x0; x <= _view.x1; x++) {
      if (x < 0 || y < 0 || x >= snap.w || y >= snap.h) continue;
      const tc = snap.terrain[y * snap.w + x];
      if (tc === 2 || tc === 3 || tc === 8) drawTerrainTile(x, y, tc);
    }
  if (walls) for (const o of snap.objects || []) {
    if (o.x < _view.x0 || o.x > _view.x1 || o.y < _view.y0 || o.y > _view.y1) continue;
    if (o.kind === 2) { floorUnderlay(o.x, o.y, 0.34); drawWall(o.x, o.y, window._wallDoorSet, o.material); }
    else if (o.kind === 8 || o.kind === 40) drawDoor(o.x, o.y, window._wallDoorSet);
  }
};`);

const snaps = {};
for (const mt of ['plains', 'desert', 'snow', 'river', 'coast', 'mountain'])
  snaps[mt] = JSON.parse(fs.readFileSync('/tmp/snap-' + mt + '.json', 'utf8'));

// best crop centre for a terrain pair: most pair adjacencies in window
function bestCrop(s, a, b) {
  const { w, h, terrain } = s; let best = null;
  for (let cy = CH / 2; cy < h - CH / 2; cy += 2)
    for (let cx = CW / 2; cx < w - CW / 2; cx += 2) {
      let score = 0, na = 0, nb = 0;
      for (let y = cy - CH / 2; y < cy + CH / 2; y++)
        for (let x = cx - CW / 2; x < cx + CW / 2; x++) {
          const c = terrain[y * w + x];
          if (c === a) na++; else if (c === b) nb++;
          if ((c === a && terrain[y * w + x + 1] === b) || (c === b && terrain[y * w + x + 1] === a)) score++;
          if ((c === a && terrain[(y + 1) * w + x] === b) || (c === b && terrain[(y + 1) * w + x] === a)) score++;
        }
      score += Math.min(na, nb, 40);
      if (!best || score > best.score) best = { cx, cy, score };
    }
  return best;
}
function bestWalls(s) {
  const { w, terrain } = s; let best = null;
  const wallSet = new Set(s.objects.filter(o => o.kind === 2).map(o => o.x + ',' + o.y));
  for (let cy = CH / 2; cy < s.h - CH / 2; cy += 2)
    for (let cx = CW / 2; cx < w - CW / 2; cx += 2) {
      let score = 0;
      for (let y = cy - CH / 2; y < cy + CH / 2; y++)
        for (let x = cx - CW / 2; x < cx + CW / 2; x++) {
          if (wallSet.has(x + ',' + y)) score += 10;
          if (terrain[y * w + x] === 2) score += 1;
        }
      if (!best || score > best.score) best = { cx, cy, score };
    }
  return best;
}

// [label, map, codeA, codeB, artificialStraightExpected]
const PAIRS = [
  ['沙/草（綠洲緣）', 'desert', 4, 0, 0],
  ['沃土/草（綠洲）', 'desert', 1, 0, 0],
  ['沃土/沙（綠洲）', 'desert', 1, 4, 0],
  ['淺水/沃土（綠洲岸）', 'desert', 5, 1, 0],
  ['岩/沙（沙漠山丘）', 'desert', 8, 4, 0],
  ['草/岩（山體）', 'plains', 0, 8, 0],
  ['泥/草', 'plains', 1, 0, 0],
  ['沙/草（平原沙斑）', 'plains', 4, 0, 0],
  ['沙/淺水（河岸）', 'river', 4, 5, 0],
  ['草/淺水（河岸）', 'river', 0, 5, 0],
  ['淺水/深水（河道）', 'river', 5, 6, 0],
  ['泥/沙', 'plains', 1, 4, 0],
  ['泥/岩', 'plains', 1, 8, 0],
  ['岩/雪（雪原山體）', 'snow', 8, 7, 0],
  ['淺水/雪（雪岸）', 'snow', 5, 7, 0],
  ['泥/淺水', 'river', 1, 5, 0],
  ['河岸/淺水（T-WEB-112）', 'river', 9, 5, 0],
  ['河岸/草（T-WEB-112）', 'river', 9, 0, 0],
  ['沙洲/深水（河中島）', 'river', 4, 6, 0],
  ['河岸/雪（冰川岸）', 'snow', 9, 7, 0],
  ['深水/沙（三角洲）', 'coast', 6, 4, 0],
  ['岩/淺水', 'mountain', 8, 5, 0],
  ['地板/草（人工直邊）', 'plains', 2, 0, 1],
  ['地板/沙（人工直邊）', 'desert', 2, 4, 1],
  ['地板/雪（人工直邊）', 'snow', 2, 7, 1],
];
const cells = [];
for (const [label, mt, a, b, art] of PAIRS) {
  snap = snaps[mt];
  
  const { cx, cy, score } = bestCrop(snap, a, b);
  ops = []; globalThis.__draw(cx, cy, false);
  cells.push({ label, map: mt, art, mech: art ? '人工銜接' : 'dual-grid', score, cx, cy, ops,
    ox: (cx - CW / 2) * T, oy: (cy - CH / 2) * T });
}
// road: no road in fresh snapshots (player-built) -- paint a road
// strip + floor patch onto the real plains terrain, labelled as such
{
  snap = JSON.parse(JSON.stringify(snaps.plains));
  const { cx, cy } = bestCrop(snaps.plains, 4, 0);
  for (let x = cx - 6; x < cx + 6; x++)
    for (let y = cy - 1; y <= cy + 1; y++) snap.terrain[y * snap.w + x] = 3;
  
  ops = []; globalThis.__draw(cx, cy, false);
  cells.push({ label: '道路/自然（合成路帶）', map: 'plains*', art: 1, mech: '人工銜接',
    score: -1, cx, cy, ops, ox: (cx - CW / 2) * T, oy: (cy - CH / 2) * T });
}
// wall/floor/door reference (T-WEB-68/69)
{
  snap = snaps.plains;
  
  const { cx, cy, score } = bestWalls(snap);
  ops = []; globalThis.__draw(cx, cy, true);
  cells.push({ label: '牆/地板/門（參照）', map: 'plains', art: 1, mech: '人工銜接',
    score, cx, cy, ops, ox: (cx - CW / 2) * T, oy: (cy - CH / 2) * T });
}
console.log(JSON.stringify({ T, CW, CH, cells }));
