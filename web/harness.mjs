// Client harness: feeds a REAL core snapshot into the web client script
// under DOM/canvas stubs and asserts one full loop() frame renders
// without throwing and actually draws pawns/objects/pawnbar/minimap.
//
// Why: 2026-12-29 the demo showed empty grass. loop() called
// drawTerrainTile(), which was never defined; the first non-grass
// terrain cell threw ReferenceError, setTimeout(loop) was never
// reached, and objects/pawns/pawnbar/minimap/decisions never rendered.
// The old synthetic-snapshot harness missed it because its terrain was
// all grass (code 0), so the undefined function was never called.
// This harness therefore requires a real snapshot (non-grass terrain,
// objects, pawns, decisions) and fails if those are absent.
//
// Usage:
//   cargo run --bin web -- 18099 &   (in core/)
//   curl -s http://127.0.0.1:18099/snapshot > /tmp/snap.json
//   node web/harness.mjs /tmp/snap.json [web/index.html]
import fs from 'node:fs';
import vm from 'node:vm';

const snapPath = process.argv[2] || '/tmp/snap.json';
const htmlPath = process.argv[3] || new URL('./index.html', import.meta.url).pathname;
const snap = JSON.parse(fs.readFileSync(snapPath, 'utf8'));

// Guard against a synthetic all-grass snapshot silently passing again.
const nonGrass = (snap.terrain || []).filter(c => c !== 0).length;
if (!nonGrass) throw new Error('snapshot terrain is all grass; use a real snapshot');
if (!(snap.pawns || []).length) throw new Error('snapshot has no pawns');
if (!(snap.objects || []).length) throw new Error('snapshot has no objects');
if (!(snap.decisions || []).length) throw new Error('snapshot has no decisions');

const html = fs.readFileSync(htmlPath, 'utf8');
const scripts = [...html.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/g)].map(m => m[1]);
if (!scripts.length) throw new Error('no <script> in ' + htmlPath);
const src = scripts.join('\n');

// ---- DOM / canvas stubs -------------------------------------------------
const drawCalls = { drawImage: 0, fillRect: 0, fillText: 0, arc: 0 };
function ctxStub() {
  const grad = { addColorStop() {} };
  return new Proxy({}, {
    get(t, k) {
      if (k in t) return t[k];
      if (k === 'canvas') return { width: 1600, height: 900 };
      if (k === 'measureText') return () => ({ width: 40 });
      if (k === 'createRadialGradient' || k === 'createLinearGradient') return () => grad;
      return (...a) => { if (k in drawCalls) drawCalls[k]++; };
    },
    set(t, k, v) { t[k] = v; return true; },
  });
}
function elStub(id) {
  return {
    id, style: {}, children: [], options: [], value: '', checked: false,
    textContent: '', innerHTML: '', width: 1600, height: 900,
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    addEventListener() {}, removeEventListener() {},
    appendChild(c) { this.children.push(c); return c; },
    querySelectorAll: () => [], querySelector: () => null,
    getContext: () => ctxStub(),
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 1600, height: 900 }),
    setAttribute() {}, focus() {}, click() {},
  };
}
const els = new Map();
const documentStub = {
  getElementById(id) { if (!els.has(id)) els.set(id, elStub(id)); return els.get(id); },
  createElement(tag) { return elStub(tag); },
  querySelectorAll: () => [],
  querySelector: () => null,
  addEventListener() {},
  body: elStub('body'),
};
class ImageStub {
  constructor() { this.complete = true; this.naturalWidth = 64; this.naturalHeight = 128; this.width = 64; this.height = 128; }
  set src(v) { this._src = v; if (this.onload) this.onload(); }
  get src() { return this._src; }
}

let loopError = null;
const listeners = {};
const sandbox = {
  console, performance, Math, JSON, Set, Map, Promise, Date, Error,
  document: documentStub,
  Image: ImageStub,
  WebAssembly, TextEncoder, TextDecoder, Response,
  fetch: async (url) => {
    if (String(url).includes('.wasm')) { // pages client: real core WASM
      const p = new URL('../core/target/wasm32-unknown-unknown/release/nuwa_core.wasm',
        import.meta.url).pathname;
      return new Response(fs.readFileSync(p),
        { headers: { 'content-type': 'application/wasm' } });
    }
    if (String(url).includes('/snapshot'))
      return { json: async () => JSON.parse(JSON.stringify(snap)) };
    return { json: async () => ({}) };
  },
  setTimeout: (fn) => 0,          // do not recurse; we drive loop() manually
  setInterval: () => 0,
  clearTimeout() {}, clearInterval() {},
  requestAnimationFrame: () => 0,
  addEventListener(type, fn) { (listeners[type] ||= []).push(fn); },
  innerWidth: 1600, innerHeight: 900, devicePixelRatio: 1,
  localStorage: { getItem: () => null, setItem() {} },
  location: { href: 'http://127.0.0.1/' },
  navigator: {},
  alert() {},
};
sandbox.window = sandbox;
sandbox.globalThis = sandbox;
vm.createContext(sandbox);

// The script calls loop() at load; capture its rejection.
process.on('unhandledRejection', e => { loopError = e; });
vm.runInContext(src, sandbox, { filename: htmlPath });
await new Promise(r => setTimeout(r, 300));
await sandbox.loop(); // second frame: interpolation/BFS paths too
// Home key returns camera to camp after panning away
vm.runInContext('camX=10;camY=10;follow=1;', sandbox);
for (const fn of listeners.keydown || [])
  fn({ key: 'Home', target: { tagName: 'BODY' }, preventDefault() {} });

if (loopError) {
  console.error('FAIL loop() threw:', loopError.stack || loopError);
  process.exit(1);
}
// Agriculture / Schedule / Assign panels against the real snapshot:
// inject one growing zone + mature crop, render panels + zone card.
vm.runInContext(`
  snap.zones.push({x:44,y:44,kind:7,crop:'rice',fertility:1.0,
    growth:1,plant_crop:'rice',mature:true});
  snap.crops.push({x:44,y:44,crop:'rice',growth:1});
  renderSchedule(); renderAssign(); renderAi();
  selObj={type:'zone',x:44,y:44,kind:7};
  renderObjInfo(); renderObjActs();
`, sandbox);
const schedHtml = els.get('schedgrid')?.innerHTML || '';
const assignHtml = els.get('assigngrid')?.innerHTML || '';
const objInfo = els.get('info')?.innerHTML || '';
const objActs = els.get('acts')?.innerHTML || '';
const aiInfo = els.get('aiinfo')?.textContent || '';
const state = vm.runInContext(
  '({camX,camY,dbgLogLen:(typeof dbgLog!=="undefined"?dbgLog.length:-1),loopErr:window._loopErr||null})',
  sandbox);
if (state.loopErr) { console.error('FAIL loop frame error:', state.loopErr); process.exit(1); }
const pawnbar = els.get('pawnbar')?.innerHTML || '';
// Direction visibility / speech bubble / menu customization / sprite
// aspect (2026-12-29): exercise the client functions directly.
const extra = vm.runInContext(`
  drawSpeech({speech:{text:'今天的漿果真甜，你也嚐嚐。',source:'ai'},
    job:'core:socialize'}, 100, 100);
  drawStatusIcon({job:'core:chop'}, 100, 100);
  const ar1 = spriteAspect({naturalWidth:49,naturalHeight:128});
  const ar2 = spriteAspect({naturalWidth:49,naturalHeight:128});
  // fake bottom-bar buttons + localStorage for menu layout
  const mkBtn = id => ({dataset:{menu:id}, style:{}});
  const btns = ['architect','work','ai','debug','menu'].map(mkBtn);
  document.querySelectorAll = () => btns;
  let savedMenu = null;
  localStorage.getItem = () => savedMenu;
  localStorage.setItem = (k,v) => { savedMenu = v; };
  localStorage.removeItem = () => { savedMenu = null; };
  toggleMenuItem('debug', false);
  moveMenuItem('ai', -1);
  const layout = menuLayout();
  renderMenuSettings();
  const menuHtml = document.getElementById('menusettings').innerHTML;
  ({ar1, ar2, order: layout.order, hidden: [...layout.hidden],
    menuHtml, savedMenu})
`, sandbox);
const tick = els.get('tick')?.textContent || '';
// Survival top bar / fixed pawn cards / debug bullets (2026-12-29):
// force clean_water absent from stock (the reported bug) and assert
// the top bar still shows 飲水 0 with crit class; debug AI audit
// renders bullets without literal &quot;.
const surv = vm.runInContext(`
  snap.stock = {food:1, saw:1};
  renderSurvival();
  dbgLog.push({tick:9999,pawn_id:snap.pawns[0].id,action_id:'core:gather',
    decided_by:'l3',ai_audit:{status:'ok',reason:'manual',goal:'補水',
    focus_action:'core:gather',rationale:'飲水不足',
    raw_summary:JSON.stringify({goal:'補水',focus_action:'core:gather',
      rationale:'飲水不足'})}});
  renderDebug();
  ({survHtml:document.getElementById('survival').innerHTML,
    resHtml:document.getElementById('resources').innerHTML,
    dbgText:document.getElementById('debuglog').textContent})
`, sandbox);
// Water chain (2026-12-29): river deep/shallow in real snapshot,
// well + water terrain cards offer fetch, production blockage alert
// text present, survival bar shows raw water.
const waterUi = vm.runInContext(`
  snap.objects.push({x:47,y:50,kind:18,durability:150,
    max_durability:150,quantity:1,yield_item:'raw_water',
    yield_count:4,material:null,bed_owner:null,regrow_in:null});
  selObj={type:'object',x:47,y:50,kind:18};
  renderObjInfo(); renderObjActs();
  const wellInfo=document.getElementById('info').innerHTML;
  const wellActs=document.getElementById('acts').innerHTML;
  const deepIdx=snap.terrain.indexOf(6);
  const dx=deepIdx%snap.w, dy=Math.floor(deepIdx/snap.w);
  selObj={type:'terrain',x:dx,y:dy,kind:6};
  renderObjInfo(); renderObjActs();
  drawTerrainTile(dx,dy,6); drawTerrainTile(dx,dy,5); drawWell(47,50);
  ({wellInfo,wellActs,
    deepInfo:document.getElementById('info').innerHTML,
    deepActs:document.getElementById('acts').innerHTML})
`, sandbox);
const checks = [
  ['tick rendered', /tick \d+/.test(tick)],
  ['pawnbar lists pawns', snap.pawns.every(p => pawnbar.includes(p.name.split('（')[0]))],
  ['canvas drew images (trees/pawns)', drawCalls.drawImage > snap.pawns.length],
  ['canvas fillRect (terrain/minimap)', drawCalls.fillRect > 1000],
  ['decisions fed to debug log', htmlPath.includes('pages')
    ? state.dbgLogLen > 0 : state.dbgLogLen >= snap.decisions.length],
  ['schedule panel lists pawns', snap.pawns.every(p =>
    schedHtml.includes(p.name.split('（')[0])) && schedHtml.includes('夜貓子')],
  ['assign panel lists pawns/policies', snap.pawns.every(p =>
    assignHtml.includes(p.name.split('（')[0]))
    && assignHtml.includes('未指派') && assignHtml.includes('素食')],
  ['growing zone card shows crop/fertility', objInfo.includes('稻米')
    && objInfo.includes('肥力') && objInfo.includes('已成熟')],
  ['growing zone actions offer harvest', objActs.includes('收穫')],
  ['season in snapshot', !!snap.season && !!snap.crop_defs],
  ['ai panel renders + snapshot ai config (no key)',
    !!snap.ai && !!snap.ai.config && !('api_key' in snap.ai.config)
    && aiInfo.includes('待處理請求')
    && html.includes('aiendpoint') && html.includes('測試連線')
    && html.includes('全體更新方向')],
  ['direction_effect in snapshot', snap.pawns.every(p =>
    p.direction_effect && typeof p.direction_effect.status === 'string')],
  ['pawnbar shows direction compass', !snap.pawns.some(p =>
    p.direction && p.direction.focus) || pawnbar.includes('🧭')],
  ['social_log in snapshot', Array.isArray(snap.social_log)],
  ['speech/status/sprite-aspect helpers run',
    Math.abs(extra.ar1 - 49/128) < 1e-9 && extra.ar1 === extra.ar2],
  ['menu customization persists hide+order',
    extra.hidden.includes('debug')
    && extra.order.indexOf('ai') < extra.order.indexOf('work')
    && extra.menuHtml.includes('除錯') && !!extra.savedMenu
    && html.includes('menuwin') && html.includes('nuwa_menu_layout')],
  ['no squash/bob deformation left',
    !html.includes('face*1.06') && !html.includes('ph*0.82')
    && !html.includes('bob=')],
  ['survival top bar shows drink at zero + alerts',
    surv.survHtml.includes('飲水') && surv.survHtml.includes('<b>0</b>')
    && surv.survHtml.includes('crit') && surv.survHtml.includes('人口')
    && surv.survHtml.includes('電力') && html.includes('survivalbar')],
  ['left stock excludes top-bar items, keeps others',
    surv.resHtml.includes('鋸子') && !surv.resHtml.includes('食物')],
  ['pawn cards fixed size + ellipsis',
    html.includes('width:92px;height:64px')
    && html.includes('text-overflow:ellipsis')],
  ['debug AI audit bullets, no &quot;',
    surv.dbgText.includes('• 目標：補水')
    && surv.dbgText.includes('• 焦點：')
    && surv.dbgText.includes('• 理由：飲水不足')
    && !surv.dbgText.includes('&quot;')],
  ['river deep+shallow water in snapshot',
    snap.terrain.includes(6) && snap.terrain.includes(5)
    && snap.water && snap.water.river_cells > 200
    && html.includes('深水（河流）') && html.includes('drawWell')],
  ['well card + fetch designation buttons',
    waterUi.wellInfo.includes('井') && waterUi.wellInfo.includes('生水')
    && waterUi.wellActs.includes('取水')
    && html.includes("well:'井'")],
  ['deep water card + fetch buttons',
    waterUi.deepInfo.includes('深水') && waterUi.deepInfo.includes('取水點')
    && waterUi.deepActs.includes('取水')
    && html.includes('指定取水（河邊／井）')],
  ['production blockage alerts rendered',
    Array.isArray(snap.material_alerts)
    && html.includes('生產阻塞') && html.includes('bill_station')],
  ['survival top bar shows raw water',
    surv.survHtml.includes('生水')],
  ['commander dialogue window + coverage in snapshot',
    Array.isArray(snap.player_dialogue)
    && snap.pawns.every(p => 'comm_coverage' in p
      && 'player_trust' in p)
    && html.includes('dialoguewin') && html.includes('指揮官對話')
    && html.includes('openDialogue')],
  ['layer order: low furniture, decor y-sort, bubble overlay',
    html.includes('[3,9,10,11].includes(t)?0.45')
    && !html.includes('y:1e9')
    && html.includes('overlayDraws.forEach')
    && html.includes('postDraws.forEach')],
  ['camera centred on camp', Math.abs(state.camX - 50.5) <= 2 && Math.abs(state.camY - 50.5) <= 2],
];
let fail = 0;
for (const [name, ok] of checks) {
  console.log((ok ? 'ok   ' : 'FAIL ') + name);
  if (!ok) fail++;
}
console.log('drawCalls', drawCalls, 'cam', state.camX, state.camY);
if (fail) process.exit(1);
console.log('ALL OK');
