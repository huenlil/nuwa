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
import path from 'node:path';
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
if ((snap.character_pool || []).length !== 8)
  throw new Error('snapshot character_pool must carry 8 pool characters');

const html = fs.readFileSync(htmlPath, 'utf8');
// Inline scripts + external <script src> (T-WEB-01 assets-js split),
// concatenated in document order exactly as the browser loads them.
const scripts = [...html.matchAll(
  /<script(?:[^>]*\bsrc="([^"]+)")?[^>]*>([\s\S]*?)<\/script>/g)]
  .map(m => m[1]
    ? fs.readFileSync(path.join(
        path.dirname(path.resolve(htmlPath)), m[1]), 'utf8')
    : m[2]);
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
    id, style: {}, dataset: {}, children: [], options: [], value: '', checked: false,
    textContent: '', innerHTML: '', width: 1600, height: 900,
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    _ls: {},
    addEventListener(t, fn) { (this._ls[t] ||= []).push(fn); },
    removeEventListener() {},
    dispatchEvent(ev) {
      for (const fn of this._ls[ev.type] || []) fn(ev);
      const h = this['on' + ev.type];
      if (typeof h === 'function') h(ev);
      return true;
    },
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
  localStorage: { length: 0, key: () => null, getItem: () => null, setItem() {}, removeItem() {} },
  location: { href: 'http://127.0.0.1/' },
  navigator: {},
  MouseEvent: class { constructor(type, o = {}) {
    this.type = type; Object.assign(this, o);
    this.offsetX = o.clientX; this.offsetY = o.clientY;
    this.preventDefault = () => {}; } },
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
const objInfo = els.get('objinfo')?.innerHTML || '';
const objActs = els.get('objacts')?.innerHTML || '';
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
// Diff merge + version + complete 128 frames (2026-12-31 batch):
// applySnapDiff must merge set/unset/arr/keyed and reject a stale base.
const diffTest = vm.runInContext(`
  const base={tick:10,version:'abc1234',terrain:[0,0,0],tiles:[0,0,0],
    objects:[{x:1,y:1,kind:1},{x:2,y:2,kind:3}],
    pawns:[{id:0,x:5},{id:1,x:6}],stock:{food:1},gone:1};
  const merged=applySnapDiff(base,{diff:true,base_tick:10,tick:11,
    set:{stock:{food:2}},unset:['gone'],arr:{terrain:[[1,5]]},
    keyed:{objects:{upsert:[{x:2,y:2,kind:2},{x:3,y:3,kind:8}],
      remove:['1,1']},
      pawns:{upsert:[{id:1,x:9}],remove:[]}}});
  ({ok:!!merged && merged.tick===11 && merged.stock.food===2
      && !('gone' in merged) && merged.terrain[1]===5
      && merged.objects.length===2
      && merged.objects.find(o=>o.x===2).kind===2
      && merged.objects.some(o=>o.x===3)
      && merged.pawns.find(p=>p.id===1).x===9,
    stale:applySnapDiff({tick:99},{diff:true,base_tick:10,tick:11})===null,
    frames:CHARFRAMES.length===8
      && CHARFRAMES.every(r=>r.length===23&&r.every(Boolean)),
    frameSel:(()=>{const P=(o)=>Object.assign({id:0,x:0,y:0,alive:true,mood:60,sleep:80},o);
      return pawnFrameName(P({job:'core:eat'}),false,0)==='eat'
      && pawnFrameName(P({job:'core:drink_water'}),false,0)==='eat'
      && pawnFrameName(P({job:'core:attack'}),false,0)==='attack'
      && pawnFrameName(P({job:'core:shoot'}),false,0)==='attack'
      && pawnFrameName(P({job:'core:relax'}),false,0)==='sit'
      && pawnFrameName(P({alive:false}),false,0)==='downed'
      && pawnFrameName(P({health:{downed:true}}),false,0)==='downed'
      && pawnFrameName(P({job:'core:sleep'}),false,0)==='sleep'
      // T-ART-07 station back frame: facility north/east/west -> work_back,
      // facility south (pawn faces player) -> front work; chop stays work
      && pawnFrameName(P({job:'core:bill',job_target:{x:0,y:-1}}),false,0)==='work_back'
      && pawnFrameName(P({job:'core:research',job_target:{x:1,y:0}}),false,0)==='work_side' // T-ART-09 facility east -> side profile
      && pawnFrameName(P({job:'core:bill',job_target:{x:0,y:1}}),false,0)==='work'
      && pawnFrameName(P({job:'example.survival_workshop:preserve_food',job_target:{x:0,y:-1}}),false,0)==='work_back'
      && pawnFrameName(P({job:'core:chop',job_target:{x:0,y:-1}}),false,0)==='work'
      // T-ART-09 side profile: horizontal move/carry/idle, vertical front
      && pawnFrameName(P({job:'core:goto'}),true,0,{x:1,y:0}).startsWith('walk_side')
      && pawnFrameName(P({job:'core:goto'}),true,0,{x:-1,y:0}).startsWith('walk_side')
      && pawnFrameName(P({job:'core:goto'}),true,0,{x:0,y:1}).startsWith('walk')
      && !pawnFrameName(P({job:'core:goto'}),true,0,{x:0,y:1}).includes('side')
      && pawnFrameName(P({job:'core:haul',carrying:'wood'}),true,0,{x:1,y:0})==='carry_side'
      && pawnFrameName(P({job:''}),false,1000,{x:-1,y:0})==='idle_side'
      && pawnDirKind({x:2,y:1})==='right' && pawnDirKind({x:-2,y:1})==='left'
      && pawnDirKind({x:0,y:-1})==='back' && pawnDirKind({x:0,y:1})==='front'
      // T-ART-09 social facing: partner east/west -> talk_side
      && (()=>{const keep=snap.pawns;snap.pawns=[P({id:0}),P({id:1,x:3,y:0})];
        const r=pawnFrameName(P({job:'core:socialize',speech:{text:'hi',listener_id:1}}),false,0)==='talk_side';
        snap.pawns=keep;return r;})();})(),
    verEl:document.getElementById('ver').textContent})
`, sandbox);
const tick = els.get('tick')?.textContent || '';
const tickTitle = els.get('tick')?.title || '';
// Survival top bar / fixed pawn cards / debug bullets (2026-12-29):
// force clean_water absent from stock (the reported bug) and assert
// the top bar still shows 飲水 0 with crit class; debug AI audit
// renders bullets without literal &quot;.
const surv = vm.runInContext(`
  snap.stock = {food:1, saw:1, preserved_food:2, raw_water:3}; // plank/wood zero: T-WEB-31 hidden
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
  const wellInfo=document.getElementById('objtitle').textContent+document.getElementById('objinfo').innerHTML; // T-WEB-106 title in header
  const wellActs=document.getElementById('objacts').innerHTML;
  const deepIdx=snap.terrain.indexOf(6);
  const dx=deepIdx%snap.w, dy=Math.floor(deepIdx/snap.w);
  selObj={type:'terrain',x:dx,y:dy,kind:6};
  renderObjInfo(); renderObjActs();
  drawTerrainTile(dx,dy,6); drawTerrainTile(dx,dy,5); drawWell(47,50);
  ({wellInfo,wellActs,
    deepInfo:document.getElementById('objtitle').textContent+document.getElementById('objinfo').innerHTML,
    deepActs:document.getElementById('objacts').innerHTML})
`, sandbox);
// Water tanks + save UI (2026-12-29): tank card level, top-bar tank
// chip, save window renders slots/settings for both backends.
const tankSaveUi = vm.runInContext(`
  snap.objects.push({x:47,y:52,kind:13,durability:100,
    max_durability:100,quantity:1,yield_item:null,yield_count:0,
    material:null,bed_owner:null,regrow_in:null,
    stored_item:'clean_water',stored_count:30,tank_capacity:50});
  snap.water={...(snap.water||{}),tanks:1,tank_clean:30,tank_raw:0,
    tank_capacity:50,tank_capacity_total:50};
  snap.stock={...(snap.stock||{}),clean_water:30};
  renderSurvival(); drawWaterTank(47,52,snap.objects[snap.objects.length-1]);
  selObj={type:'object',x:47,y:52,kind:13};
  renderObjInfo(); renderObjActs();
  const tankInfo=document.getElementById('objtitle').textContent+document.getElementById('objinfo').innerHTML; // T-WEB-106 title in header
  const tankActs=document.getElementById('objacts').innerHTML;
  const surv2=document.getElementById('resources').innerHTML; // T-WEB-29 tank total here
  ({tankInfo,tankActs,surv2,
    saveMode:snap.save&&snap.save.mode,
    saveAutosave:snap.save&&snap.save.autosave,
    savePop:snap.save&&snap.save.meta&&snap.save.meta.population})
`, sandbox);
const extraUi = vm.runInContext(`
  // sleeping bag object card + mood sources + focus + incidents
  snap.objects.push({x:48,y:48,kind:19,durability:40,
    max_durability:40,quantity:1,bed_owner:null,indoor:false,
    uses:3,uses_since_maintenance:3,fault_risk:0,burning:false,
    broken:false});
  selObj={type:'object',x:48,y:48,kind:19};
  renderObjInfo(); renderObjActs();
  const bagInfo=document.getElementById('objtitle').textContent+document.getElementById('objinfo').innerHTML; // T-WEB-106 title in header
  const bagActs=document.getElementById('objacts').innerHTML;
  drawSleepingBag(48,48);
  snap.incidents=[{id:0,kind:'fire',x:51,y:50,status:'active'}];
  snap.event_details=[{tick:1,kind:'incident_fire',x:51,y:50,
    text:'fire'}];
  focusCamera(51,50);
  const camOk = camX===51.5 && camY===50.5;
  ({bagInfo,bagActs,camOk,
    moodSources:(snap.pawns[0].mood_sources||[]).length,
    indoor:typeof snap.pawns[0].indoor,
    prefabs:(snap.prefabs||[]).map(d=>d.id).join(',')})
`, sandbox);

// Physical power + RW research tree (2026-12-29): real snapshot must
// carry entity-based power + tech defs; cards/draw/research render.
const powerResearchUi = vm.runInContext(`
  renderSurvival(); renderResearch(); buildArchMenu(); renderBills();
  const survP=document.getElementById('survival').innerHTML;
  const techHtml=document.getElementById('tech').innerHTML;
  const solar=(snap.objects||[]).find(o=>o.kind===20);
  const battery=(snap.objects||[]).find(o=>o.kind===23);
  let solarInfo='',batteryInfo='';
  if(solar){selObj={type:'object',x:solar.x,y:solar.y,kind:20};
    renderObjInfo();renderObjActs();drawSolarPanel(solar.x,solar.y,solar);
    solarInfo=document.getElementById('objtitle').textContent+document.getElementById('objinfo').innerHTML;}
  if(battery){selObj={type:'object',x:battery.x,y:battery.y,kind:23};
    renderObjInfo();renderObjActs();drawBattery(battery.x,battery.y,battery);
    batteryInfo=document.getElementById('objtitle').textContent+document.getElementById('objinfo').innerHTML;}
  drawWindTurbine(55,48,{kind:21,broken:false,power_output:10});
  drawWoodGenerator(55,50,{kind:22,broken:false,power_output:25,fuel:1.5});
  drawRelay(56,50,{kind:24,broken:false,powered:true});
  drawLamp(56,48,{kind:11,powered:false});
  drawHeater(57,48,{kind:12,powered:false});
  const archHtml=document.getElementById('archbtns').innerHTML;
  ({survP,techHtml,solarInfo,batteryInfo,archHtml,
    power:snap.power,researchDefs:(snap.research&&snap.research.defs)||[],
    blueprintDefs:snap.blueprint_defs||[],recipes:snap.recipes||[]})
`, sandbox);

// Commander missions + social capital + boot autoload (2026-12-29)
const missionUi = vm.runInContext(`
  snap.missions=[{id:0,title:'建造可住 4 人的房子',kind:'house',
    target_count:4,status:'active',blueprint_done:10,
    blueprint_total:90,goal_current:0,progress_pct:11,
    anchors:[{x:58,y:40}],steps:['分解：2 間雙人小木屋'],
    reward:{trust:10,kind:'social_only'}}];
  snap.leader_id=snap.pawns[0].id;
  snap.pawns[0].social_status=20;snap.pawns[0].social_influence=15;
  snap.pawns[0].faction='commander_circle';snap.pawns[0].is_leader=true;
  renderMissions();
  ({missionHtml:document.getElementById('missionlist').innerHTML,
    missions:snap.missions,leader:snap.leader_id})
`, sandbox);

// Washi design tokens + weather (Godot_spec.md section 4): fallback
// label without snapshot.weather, kind+temperature rendering, and
// rain/snow fx start/stop on the overlay canvas.
const weatherUi = vm.runInContext(`
  const wt = [weatherText(null), weatherText({}),
    weatherText({kind:'rain',temperature_c:12.34,precipitation:0.6,wind_speed:3}),
    weatherText({kind:'snow',temperature_c:-2,precipitation:0.4}),
    weatherText({kind:'clear',temperature_c:21,precipitation:0}),
    weatherText({kind:'mystery_kind'})];
  updateWeatherFx({kind:'rain',temperature_c:12,precipitation:0.8,wind_speed:4});
  const rainMode = wxFx.mode;
  wxFxFrame(1000); wxFxFrame(1016);
  const rainParts = wxFx.parts.length;
  updateWeatherFx({kind:'snow',temperature_c:-3,precipitation:0.4});
  const snowMode = wxFx.mode;
  wxFxFrame(2000);
  updateWeatherFx({kind:'clear',temperature_c:20,precipitation:0});
  const ws=[weatherShort({kind:'clear',temperature_c:32.4}),
    weatherShort({kind:'snow',temperature_c:-3.6}),
    weatherShort(null), weatherShort({})];
  ({wt, ws, rainMode, rainParts, snowMode, afterClear: wxFx.mode});
`, sandbox);

// Medical/trade/animals/skill XP/faction demands (2026-12-29):
// real snapshot must carry the new blocks; systems window renders
// all four tabs; animal/caravan drawing runs.
const systemsUi = vm.runInContext(`
  openSystems('wildlife');
  const wildHtml=document.getElementById('sysbody').innerHTML;
  openSystems('animals');
  const animalsHtml=document.getElementById('sysbody').innerHTML;
  snap.trade={batteries:7,next_arrival_tick:9999,caravan:{
    id:0,x:46,y:54,arrived_tick:1,leaves_tick:9999,
    stock:{medicine:4,wood:20},
    prices:{medicine:{buy:6,sell:3},wood:{buy:2,sell:1}}}};
  openSystems('trade');
  const tradeHtml=document.getElementById('sysbody').innerHTML;
  snap.factions={groups:[{faction:'autonomists',
      members:[snap.pawns[0].id],grievance:42}],
    demands:[{id:0,faction:'autonomists',kind:'medical_care',
      status:'pending',deadline_tick:9999,detail:'成員傷病未治療'}]};
  openSystems('factions');
  const factionHtml=document.getElementById('sysbody').innerHTML;
  drawAnimal({species:'goat',x:48,y:52,tamed:true,pet:false});
  drawAnimal({species:'rabbit',x:49,y:52,tamed:true,pet:true});
  // Animal/object animation (2026-12-29): all 30 frames embedded,
  // frame selection walk/eat/sleep, object anim helpers run.
  const animalFramesOk=['rabbit','chicken','fox','deer','goat','wolf']
    .every(sp=>['idle','walk1','walk2','eat','sleep']
      .every(fr=>!!ANIMALFRAMES[sp][fr]));
  const walkFrame=animalFrameName({id:1,hunger:90},true,0);
  const savedTime=snap.time;
  snap.time={phase:'day'}; // eat frame must not depend on snapshot hour
  const eatFrame=animalFrameName({id:1,hunger:10},false,0);
  snap.time={phase:'night'};
  const sleepFrame=animalFrameName({id:0,hunger:90},false,1000);
  snap.time=savedTime;
  for(const sp of ['rabbit','chicken','fox','deer','goat','wolf'])
    drawAnimal({id:777,species:sp,x:47,y:52,hunger:90});
  drawHostile({id:778,kind:'wolf',x:46,y:52,hp:20,max_hp:30});
  drawFlames(100,100,0.5,1); drawSmokePuffs(100,80,0.5,1,true);
  drawSparks(100,100,0.5); drawDoor(50,50); drawDoor(50,50);
  drawTerrainTile(40,50,6); drawTerrainTile(41,50,5);
  drawStove(52,50,true); drawWorkbench(52,51,true);
  drawCraftingBench(53,50,true); drawResearchBench(52,48,true);
  // Mineral sparkle (2026-12-29): glint envelope over one cycle,
  // gold brightest, coal/stone faint; every kind draws.
  const glintMax=(kind)=>{let m=0;for(let t=0;t<2800;t+=40)
    for(const g of mineralGlints(kind,44,44,t))m=Math.max(m,g.alpha);
    return m;};
  const goldGlint=glintMax('gold'),coalGlint=glintMax('coal'),
        stoneGlint=glintMax('stone');
  for(const k of ['iron','gold','coal','scrap','wreck','parts','stone'])
    drawResource({k,x:44,y:44});
  const doorOpenAmt=DOOR_OPEN['50,50'];
  // Tree species / big tree / bamboo grove (2026-12-29): draw
  // every species + a 2x2 anchor; snapshot carries core species.
  for(const sp of ['pine','cedar','bamboo','broadleaf','dead'])
    drawTree({x:44,y:44,kind:1,species:sp,footprint:1});
  drawTree({x:44,y:44,kind:1,species:'cedar',footprint:2});
  const treeSpeciesOk=['pine','cedar','bamboo','broadleaf','dead']
    .every(sp=>treeSpecies({x:1,y:1,species:sp})===sp)
    && TREE_ZH.cedar==='杉木' && TREE_ZH.bamboo==='竹叢';
  const snapTrees=(snap.objects||[]).filter(o=>o.kind===1);
  const snapSpecies=new Set(snapTrees.map(o=>o.species));
  const snapBig=snapTrees.filter(o=>(o.footprint||1)>=2).length;
  const snapMembers=snapTrees.filter(o=>o.anchor).length;
  ({wildHtml,animalsHtml,tradeHtml,factionHtml,
    animals:snap.animals,trade:snap.trade,factions:snap.factions,
    animalFramesOk,walkFrame,eatFrame,sleepFrame,doorOpenAmt,
    goldGlint,coalGlint,stoneGlint,
    treeSpeciesOk,snapSpecies:[...snapSpecies],snapBig,snapMembers,
    workGroups:snap.work_groups,
    skills:snap.pawns[0].skills,
    health:snap.pawns[0].health,
    recipes:snap.recipes||[]})
`, sandbox);

// Hunt/slaughter + remote trade + leader + clothing/rescue +
// soil moisture (2026-12-29): core fields may not be in the real
// snapshot yet, so inject fakes; also render once with the fields
// absent to prove defensive optional chaining does not throw.
const batchUi = vm.runInContext(`
  const savedAnimals=snap.animals, savedTrade=snap.trade,
        savedLeader=snap.leader;
  delete snap.leader;
  snap.trade={batteries:3,next_arrival_tick:9999,caravan:null};
  openSystems('trade');
  const tradeNoComm=document.getElementById('sysbody').innerHTML;
  openSystems('factions');
  const factionNoLeader=document.getElementById('sysbody').innerHTML;
  snap.animals=[
   {id:901,species:'deer',x:40,y:40,tamed:false,pet:false,owner_id:null,
    tame_progress:0.2,tame_designated:false,hunt_designated:true,
    slaughter_designated:false,meat_yield:12,leather_yield:4},
   {id:902,species:'goat',x:41,y:41,tamed:true,pet:false,
    owner_id:snap.pawns[0].id,product:'milk',tame_progress:1,
    tame_designated:false,hunt_designated:false,
    slaughter_designated:false,meat_yield:8,leather_yield:3},
   {id:903,species:'chicken',x:42,y:42,tamed:true,pet:false,
    owner_id:null,product:'egg',tame_progress:1,tame_designated:false,
    slaughter_designated:true,meat_yield:2,leather_yield:0}];
  openSystems('wildlife');
  const wildHunt=document.getElementById('sysbody').innerHTML;
  openSystems('animals');
  const tamedSlaughter=document.getElementById('sysbody').innerHTML;
  snap.trade={batteries:20,next_arrival_tick:9999,caravan:null,
   comm_available:true,comm_kind:'terminal',remote_markup:1.5,
   remote_delivery_ticks:600,remote_fee:2,
   remote_catalogue:[{item:'medicine',price:9},{item:'meal',price:3}],
   remote_orders:[{id:7,item:'cloth',count:5,cost:17,status:'pending',
     eta_tick:snap.tick+600}]};
  openSystems('trade');
  const tradeRemote=document.getElementById('sysbody').innerHTML;
  snap.leader={id:snap.pawns[0].id,name:snap.pawns[0].name,
   mode:'appointed',appointed_id:snap.pawns[0].id,work_bonus:0.1,
   votes:snap.pawns.map((p,i)=>({pawn_id:p.id,name:p.name,
     votes:snap.pawns.length-i,score:10-i}))};
  snap.leader_id=snap.pawns[0].id;
  openSystems('factions');
  const factionLeader=document.getElementById('sysbody').innerHTML;
  renderMissions();
  const missionLeader=document.getElementById('missionlist').innerHTML;
  snap.zones.push({x:43,y:43,kind:7,crop:'rice',fertility:0.9,
   growth:0.5,plant_crop:'rice',mature:false,moisture:0.65,
   irrigated:true});
  snap.crops.push({x:43,y:43,crop:'rice',growth:0.5,moisture:0.6});
  selObj={type:'zone',x:43,y:43,kind:7};
  renderObjInfo();
  const zoneMoisture=document.getElementById('objinfo').innerHTML;
  selObj=null;
  const i18n={meal:itemZh('meal'),cheese:itemZh('cheese'),
   meat:itemZh('meat'),leather:itemZh('leather'),cloth:itemZh('cloth'),
   clothing:itemZh('clothing'),hunt:jobZh('core:hunt'),
   slaughter:jobZh('core:slaughter'),rescue:jobZh('core:rescue'),
   irrigate:jobZh('core:irrigate')};
  snap.animals=savedAnimals; snap.trade=savedTrade;
  if(savedLeader===undefined)delete snap.leader;
  else snap.leader=savedLeader;
  ({tradeNoComm,factionNoLeader,wildHunt,tamedSlaughter,tradeRemote,
    factionLeader,missionLeader,zoneMoisture,i18n})
`, sandbox);
// Inspector clothing/rescue: the index client refetches /snapshot
// in loop(), so stub fetch to return the mutated snap; the pages
// client reads its WASM snapshot (cannot inject), so there the
// checks assert the wiring strings instead.
let inspectorHtml = '', inspectorActs = '', evHtml2 = '', pawnbar2 = '';
if (!htmlPath.includes('pages')) {
  await vm.runInContext(`
    snap.pawns[0].clothing='clothing';
    snap.pawns[0].needs_rescue=true;
    snap.pawns[0].prosthetics=['prosthetic_leg'];
    snap.pawns[0].leader_assignment={leader_id:snap.pawns[1].id,
      action_id:'core:gather',reason:'食物短缺',assigned_tick:100,
      expires_tick:1900,status:'accepted'};
    snap.pawns[1].away=true; snap.pawns[1].expedition_id=7;
    snap.stock={...(snap.stock||{}),prosthetic_arm:1};
    snap.expeditions=[{id:7,name:'北境廢墟遠征',seed:12345,
      biome:'ruins',destination:'北境廢墟',
      member_ids:[snap.pawns[1].id],supplies:{food:6,clean_water:4},
      depart_tick:snap.tick-100,eta_tick:snap.tick+500,
      status:'exploring',progress:0.4,findings:['發現零件堆']}];
    snap.incidents=[
      {id:3,kind:'refugee',x:51,y:50,status:'pending',name:'阿禾',
       expires_tick:snap.tick+600},
      {id:4,kind:'caravan_ambush',x:46,y:54,status:'active',
       name:'商隊'},
      {id:5,kind:'equipment_failure',x:52,y:52,status:'active',
       name:'sprinkler'},
      {id:6,kind:'tank_leak',x:47,y:52,status:'active'}];
    fetch=async()=>({json:async()=>snap});
    sel=snap.pawns[0].id; selObj=null;
    loop()`, sandbox);
  inspectorHtml = els.get('info')?.innerHTML || '';
  inspectorActs = els.get('acts')?.innerHTML || '';
  evHtml2 = els.get('trackerlines')?.innerHTML || ''; // T-WEB-29
  pawnbar2 = els.get('pawnbar')?.innerHTML || '';
}

// Recipes/sprinkler/away/expeditions/incidents/leader assignments/
// prosthetic install (2026-12-29 batch): core schema syncing
// separately, so inject synthetic snapshot fields and capture the
// exact postJson payloads (Pages routes asserted as wiring below).
const batch2Ui = await vm.runInContext(`(async()=>{
  snap.stock={...(snap.stock||{}),prosthetic_arm:1,
    neural_implant:1,food:20,clean_water:20};
  snap.recipes=[...(snap.recipes||[]),
    {id:'cook_potato_meal',station:'stove',tool:'pot',unlocked:true},
    {id:'cook_rice_meal',station:'stove',tool:'pot',unlocked:true},
    {id:'make_prosthetic_arm',station:'crafting_bench',
     tool:'wrench',unlocked:true},
    {id:'make_prosthetic_leg',station:'crafting_bench',
     tool:'wrench',unlocked:true},
    {id:'make_neural_implant',station:'crafting_bench',
     tool:'wrench',unlocked:true}];
  renderBills();
  const recipeHtml=document.getElementById('recipelist').innerHTML;
  const i18n2={arm:itemZh('prosthetic_arm'),
    leg:itemZh('prosthetic_leg'),implant:itemZh('neural_implant'),
    armEn:itemLabel('prosthetic_arm'),
    cook:recipeZh('cook_potato_meal'),
    rice:recipeZh('cook_rice_meal')};
  // sprinkler: production blueprint + card + draw variants
  snap.objects.push({x:52,y:52,kind:25,durability:90,
    max_durability:100,quantity:1,bed_owner:null,indoor:false,
    uses:5,uses_since_maintenance:5,fault_risk:0.012,burning:false,
    broken:false,powered:true,power_use:2,sprinkler_radius:3,
    sprinkler_active:true});
  snap.blueprint_defs=[...(snap.blueprint_defs||[]),
    {structure:'sprinkler',category:'production',
     needs:{parts:2,plank:2},durability:100,unlocked:true}];
  archCat='production';archBuilt=false;buildArchMenu();
  const collect=el=>[el.textContent||'',
    ...(el.children||[]).flatMap(collect)].join(' ');
  const archProd=collect(document.getElementById('archbtns'));
  selObj={type:'object',x:52,y:52,kind:25};hoverCell={x:52,y:52};
  renderObjInfo();renderObjActs();
  const sprinklerObj=snap.objects[snap.objects.length-1];
  drawSprinkler(52,52,sprinklerObj);
  drawSprinkler(53,52,{...sprinklerObj,broken:true,
    sprinkler_active:false});
  drawSprinkler(54,52,{...sprinklerObj,powered:false,
    sprinkler_active:false});
  const sprinklerInfo=document.getElementById('objtitle').textContent+document.getElementById('objinfo').innerHTML; // T-WEB-106 title in header
  const sprinklerActs=document.getElementById('objacts').innerHTML;
  // pawn away / prosthetics / leader assignment (both clients:
  // pages snap is the WASM snapshot object, still mutable here)
  const p0=snap.pawns[0],p1=snap.pawns[1];
  p0.prosthetics=['prosthetic_leg'];p0.job=null;p0.away=false;
  p0.leader_assignment={leader_id:p1.id,action_id:'core:gather',
    reason:'食物短缺',assigned_tick:100,expires_tick:1900,
    status:'accepted'};
  p1.away=true;p1.expedition_id=7;p1.job=null;
  snap.expeditions=[{id:7,name:'北境廢墟遠征',seed:12345,
    biome:'ruins',destination:'北境廢墟',member_ids:[p1.id],
    supplies:{food:6,clean_water:4},depart_tick:snap.tick-100,
    eta_tick:snap.tick+500,status:'exploring',progress:0.4,
    findings:['發現零件堆','地圖標記：舊水塔']}];
  snap.maps=[{id:0,name:'本營地',biome:'plains',kind:'home',
      known_resources:['wood'],status:'home',world_x:28,
      world_y:18,travel_ticks:0,travel_days:0,danger:0},
    {id:7,name:'北境廢墟',biome:'highlands',kind:'ruins',
      known_resources:['parts','steel'],status:'explored',
      world_x:34,world_y:12,travel_ticks:2940,
      travel_days:0.8,danger:2,recommended_food:6,
      recommended_water:6},
    {id:8,name:'溪谷資源點',biome:'forest',kind:'resource',
      known_resources:['wood','food'],status:'unexplored',
      world_x:24,world_y:20,travel_ticks:1680,
      travel_days:0.5,danger:1,recommended_food:4,
      recommended_water:4}];
  snap.world_map={width:56,height:36,
    tiles:Array.from({length:56*36},(_,i)=>
      i%97===0?0:2+(i%5)),
    home:{x:28,y:18},sites:snap.maps};
  snap.settlements=[
    {id:0,name:'鐵爪營地',faction:'raider_clan',biome:'highlands',
     distance_tiles:120,population:20,strength:30,wealth:80,
     relation:-65,stance:'hostile',destroyed:false,site_id:7},
    {id:1,name:'麥田公社',faction:'farmer_commune',biome:'plains',
     distance_tiles:90,population:25,strength:10,wealth:60,
     relation:55,stance:'allied',destroyed:false,site_id:8}];
  snap.expeditions[0].map_id=7;
  snap.expeditions[0].world_pos={x:31,y:15};
  snap.expeditions[0].path=[[28,18],[30,16],[34,12]];
  snap.leader={...(snap.leader||{}),id:p1.id,name:p1.name,
    mode:'elected',votes:[],last_assignment_tick:100,
    assignments:[{pawn_id:p0.id,leader_id:p1.id,
      action_id:'core:gather',reason:'食物短缺',assigned_tick:100,
      expires_tick:1900,status:'accepted'}]};
  openSystems('factions');
  const leaderAssignHtml=document.getElementById('sysbody').innerHTML;
  openExpeditions();
  const expMaps=document.getElementById('expmaps').innerHTML;
  const expMembers=document.getElementById('expmembers').innerHTML;
  const expList=document.getElementById('explist').innerHTML;
  const expSettlements=document.getElementById('expsettlements').innerHTML;
  // install button (stock + not yet installed) in inspector acts
  sel=p0.id;selObj=null;window._inspTab='gear';renderActs();
  const installActs=document.getElementById('acts').innerHTML;
  window._inspTab='status';
  // capture payloads
  window._sent=[];
  postJson=async(p,b)=>{window._sent.push([p,b]);return {ok:true};};
  pickExpSite(8);
  document.getElementById('expfood').textContent='6';
  document.getElementById('expwater').textContent='4';
  expSelected=new Set([p0.id]);
  await launchExpedition();
  const expMsgAfter=document.getElementById('expmsg').textContent;
  await recallExpedition(7);
  await incidentCmd('accept_refugee',3);
  await incidentCmd('refuse_refugee',3);
  await installProsthetic(p0.id,'prosthetic_arm');
  const incidentLabels=['fire','tank_leak','equipment_failure',
    'caravan_ambush','refugee'].map(k=>INCIDENT_ZH[k]).join(' ');
  return {recipeHtml,i18n2,archProd,sprinklerInfo,sprinklerActs,
    leaderAssignHtml,expMaps,expMembers,expList,expSettlements,installActs,
    expMsgAfter,incidentLabels,sent:window._sent,
    p0id:p0.id,p1id:p1.id};
})()`, sandbox);


// Combat/hostiles + refugee preview + expedition minimap + seed +
// tutorial (2026-12-29): core emits these fields in parallel, so
// inject the contract shapes, capture exact postJson payloads, and
// re-render with the fields deleted to prove graceful degradation.
const batch3Ui = await vm.runInContext(`(async()=>{
  const p0=snap.pawns[0],p1=snap.pawns[1];
  p0.away=false;p0.job=null;p0.weapon='rifle';p0.drafted=true;
  delete p1.weapon;delete p1.drafted;
  snap.stock={...(snap.stock||{}),knife:1,rifle:1,
    food:20,clean_water:20};
  snap.hostiles=[{id:11,kind:'raider',x:52,y:48,hp:30,max_hp:50},
    {id:12,kind:'wolf',x:48,y:52,hp:12,max_hp:20}];
  const labels=[drawHostile(snap.hostiles[0]),
    drawHostile(snap.hostiles[1])];
  const picked=pickHostile(52.5,48.5);
  const alerts=hostileAlertsHtml();
  renderSurvival();
  const survHostile=document.getElementById('survival').innerHTML;
  sel=p0.id;selSet=new Set([p0.id]);selObj=null;selHostile=null;
  window._inspTab='gear';renderActs();
  const combatActs=document.getElementById('acts').innerHTML;
  window._inspTab='status';
  selHostile=11;renderHostileInfo(snap.hostiles[0]);
  const hostileInfo=document.getElementById('objtitle').textContent+document.getElementById('objinfo').innerHTML; // T-WEB-106 title in header
  const hostileActs=document.getElementById('objacts').innerHTML;
  selHostile=null;
  const refugee={id:3,kind:'refugee',status:'pending',preview:{
    name:'阿禾',background:'流浪醫師',
    skills:{medical:9,cooking:4,construction:12},
    traits:['optimist','night_owl']}};
  const preview=previewHtml(refugee);
  const previewList=previewHtml({preview:{name:'小滿',
    background:{name:'農夫'},
    skills:[{skill:'farming',level:7},{id:'gathering',level:3}],
    traits:[{id:'kind'}]}});
  const previewEmpty=previewHtml({kind:'refugee',status:'pending'});
  snap.expeditions=[{id:7,name:'北境廢墟遠征',seed:12345,
    biome:'ruins',destination:'北境廢墟',member_ids:[p1.id],
    supplies:{food:6,clean_water:4},depart_tick:snap.tick-100,
    eta_tick:snap.tick+500,status:'exploring',progress:0.4,
    findings:['發現零件堆'],
    map_preview:{w:4,h:3,
      terrain:[0,0,1,6,0,4,5,6,2,3,0,0],
      resources:[{x:1,y:1,kind:'iron_ore'},
        {x:3,y:0,kind:'gold_ore',count:2}],
      party:{x:2,y:2}}}];
  openExpeditions();
  const expList3=document.getElementById('explist').innerHTML;
  const counts={fillRect:0,arc:0};
  const fakeCtx=new Proxy({},{get:(t,k)=>k in t?t[k]
    :(...a)=>{if(k in counts)counts[k]++;},
    set:(t,k,v)=>{t[k]=v;return true;}});
  const drawn=drawExpPreview(
    {width:180,height:140,getContext:()=>fakeCtx},
    snap.expeditions[0].map_preview);
  const drawnNull=drawExpPreview(null,null);
  snap.world_seed=987654321;
  snap.share_code='NUWA-987654321-ABCD';
  openSeed();
  const seedHtml=[document.getElementById('worldseed').textContent,
    document.getElementById('sharecode').textContent,
    document.getElementById('sharecodeinput').value];
  window._copied=null;
  navigator.clipboard={writeText:async t=>{window._copied=t;}};
  const copied=await copySeed('share_code');
  snap.tutorial={steps:[
    {id:'gather',title:'採集食物',done:true},
    {id:'water',title:'補淨水',desc:'取水後在爐灶淨化'},
    {id:'build',title:'蓋房子'}],current:1,done_all:false};
  openTutorial();
  const tutHtml=document.getElementById('tutbody').innerHTML;
  const tutDisplay=
    document.getElementById('tutorialwin').style.display;
  window._sent=[];
  postJson=async(p,b)=>{window._sent.push([p,b]);return {ok:true};};
  await equipWeapon(p0.id,'knife');
  await attackHostile(11);
  document.getElementById('seedimport').value='NUWA-111-XYZ';
  const _imp=importSeed();uiConfirmDone(true);await _imp;
  await tutorialCmd('skip');
  await tutorialCmd('reset');
  const sent=window._sent;
  const saved={hostiles:snap.hostiles,world_seed:snap.world_seed,
    share_code:snap.share_code,tutorial:snap.tutorial};
  delete snap.hostiles;delete snap.world_seed;
  delete snap.share_code;delete snap.tutorial;
  renderSeed();renderTutorial();
  const graceful={alerts:hostileAlertsHtml().length,
    seed:document.getElementById('worldseed').textContent,
    tut:document.getElementById('tutbody').innerHTML,
    weapon:weaponLabel(undefined),preview:previewHtml(null),
    map:mapPreviewHtml({id:9})};
  snap.hostiles=saved.hostiles;snap.world_seed=saved.world_seed;
  snap.share_code=saved.share_code;snap.tutorial=saved.tutorial;
  snap.incidents=[{...refugee,x:51,y:50,
    expires_tick:snap.tick+600}];
  sel=p0.id;selSet=new Set([p0.id]);selObj=null;selHostile=null;
  return {labels,pickedId:picked&&picked.id,alerts,survHostile,
    combatActs,hostileInfo,hostileActs,preview,previewList,
    previewEmpty,expList3,drawn,drawnNull,counts,seedHtml,copied,
    copiedText:window._copied,tutHtml,tutDisplay,sent,graceful,
    gearWeapon:weaponLabel(pawnWeapon({gear:{weapon:'bow'}})),
    p0id:p0.id};
})()`, sandbox);
// Index loop with the injected fields: inspector weapon/drafted,
// hostile alert + refugee preview card in events, top-bar chips.
// Pages reads its WASM snapshot (injection would be overwritten),
// so there the wiring strings are asserted instead.
let combatLoopHtml = '', combatEvHtml = '', combatSurvHtml = '';
if (!htmlPath.includes('pages')) {
  await vm.runInContext(
    'fetch=async()=>({json:async()=>snap}); loop()', sandbox);
  combatLoopHtml = (els.get('info')?.innerHTML || '')+(els.get('acts')?.innerHTML || '');
  combatEvHtml = els.get('trackerlines')?.innerHTML || ''; // T-WEB-29 tracker only
  combatSurvHtml = els.get('survival')?.innerHTML || '';
}

// Wires/power networks + bow ammo/cover + expedition per-tick
// detail (2026-12-29): core emits these in parallel, so inject the
// contract shapes, capture the reload payload, then delete the
// fields and re-render to prove graceful degradation.
const batch4Ui = await vm.runInContext(`(async()=>{
  const p0=snap.pawns[0],p1=snap.pawns[1];
  p0.away=false;p0.job=null;p0.weapon='bow';p0.drafted=true;
  p0.ammo=3;p0.weapon_detail={ammo:3,quiver:12};
  p0.combat={ammo:3,quiver:12,cover:0.4};
  snap.stock={...(snap.stock||{}),arrow:20,wire:5,steel:9,
    food:20,clean_water:20};
  snap.wires=[{x:20,y:20,network_id:1,powered:true},
    {x:21,y:20,network_id:1,powered:true},
    {x:21,y:21,network_id:1,powered:true},
    {x:25,y:25,network_id:2,powered:false}];
  snap.power={...(snap.power||{}),stored:120,cap:400,gen:30,use:18,
    outage:false,wire_count:4,networks:[
     {id:1,gen:30,use:10,stored:120,cap:200,outage:false,
      wire_cells:3,devices:4,consumers:2},
     {id:2,gen:0,use:8,stored:0,cap:200,outage:true,
      wire_cells:1,devices:2,consumers:1}]};
  snap.objects=snap.objects.filter(o=>!(o.x===26&&o.y===25)
    &&!(o.x===22&&o.y===21));
  snap.objects.push({x:22,y:21,kind:11,durability:50,
    max_durability:50,quantity:1,bed_owner:null,indoor:false,
    uses:0,uses_since_maintenance:0,fault_risk:0,burning:false,
    broken:false,powered:true,power_use:1,network_id:1},
   {x:26,y:25,kind:11,durability:50,max_durability:50,quantity:1,
    bed_owner:null,indoor:false,uses:0,uses_since_maintenance:0,
    fault_risk:0,burning:false,broken:false,powered:false,
    power_use:1,network_id:2});
  const wireDrawn=drawWires();
  renderSurvival();
  const survPower=document.getElementById('survival').innerHTML;
  const survPowerDetail=chipDetailHtml('power');
  const powerText=powerSummaryText();
  selObj={type:'object',x:26,y:25,kind:11};
  renderObjInfo();renderObjActs();
  const lampInfo=document.getElementById('objinfo').innerHTML;
  selObj={type:'terrain',x:25,y:25,kind:0};
  renderObjInfo();
  const wireCellInfo=document.getElementById('objinfo').innerHTML;
  selObj=null;
  snap.blueprint_defs=[...(snap.blueprint_defs||[]).filter(
      d=>d.structure!=='wire'),
    {structure:'wire',category:'power',needs:{steel:1},
     durability:20,unlocked:true}];
  archTab='build';archCat='power';archBuilt=false;buildArchMenu();
  const collect=el=>[el.textContent||'',
    ...(el.children||[]).flatMap(collect)].join(' ');
  const archPower=collect(document.getElementById('archbtns'));
  sel=p0.id;selSet=new Set([p0.id]);selHostile=null;
  window._inspTab='gear';renderActs(); // T-WEB-28 equip acts gear-tab only
  const bowActs=document.getElementById('acts').innerHTML;
  const weaponText=weaponDetailText(p0);
  snap.hostiles=[{id:21,kind:'raider',x:52,y:48,hp:30,max_hp:50,
    cover:0.25}];
  renderHostileInfo(snap.hostiles[0]);
  const hostileCoverInfo=document.getElementById('objinfo').innerHTML;
  selHostile=null;
  p1.away=true;p1.expedition_id=8;
  snap.expeditions=[{id:8,name:'東丘採集遠征',seed:777,
    biome:'forest',destination:'東丘',member_ids:[p1.id,p0.id],
    supplies:{food:6,clean_water:4},depart_tick:snap.tick-100,
    eta_tick:snap.tick+500,status:'exploring',phase:'gathering',
    progress:0.5,findings:[],
    party_members:[
     {pawn_id:p1.id,name:p1.name,x:5,y:6,action:'gather',
      target_x:7,target_y:6,carrying:'food',hunger:70,sleep:80},
     {pawn_id:p0.id,name:p0.name,x:8,y:9,action:'haul',
      target_x:5,target_y:6,carrying:null,hunger:60,sleep:90}],
    nodes:[{id:1,kind:'iron_ore',x:7,y:6,quantity:4},
     {id:2,kind:'wood',x:10,y:10,quantity:0}],
    loot:{iron_ore:3,food:2},
    log:[{tick:snap.tick-5,pawn_id:p1.id,action:'gather',
          text:'採到鐵礦石'},
         {tick:snap.tick-2,pawn_id:p0.id,action:'haul',
          text:'搬運回營地點'}],
    map_preview:{w:40,h:40,
      terrain:Array(1600).fill(0),
      resources:[{x:7,y:6,kind:'iron_ore',quantity:4}],
      party:{x:6.5,y:7.5},
      members:[{pawn_id:p1.id,name:p1.name,x:5,y:6,
                action:'gather'}]}}];
  openExpeditions();
  const expList4=document.getElementById('explist').innerHTML;
  const counts4={fillRect:0,arc:0,fillText:0};
  const fakeCtx4=new Proxy({},{get:(t,k)=>k in t?t[k]
    :(...a)=>{if(k in counts4)counts4[k]++;},
    set:(t,k,v)=>{t[k]=v;return true;}});
  const drawn4=drawExpPreview(
    {width:180,height:140,getContext:()=>fakeCtx4},
    snap.expeditions[0].map_preview,snap.expeditions[0]);
  window._sent=[];
  postJson=async(p,b)=>{window._sent.push([p,b]);return {ok:true};};
  await reloadWeapon(p0.id);
  const sent4=window._sent;
  // graceful: fields absent
  const savedWires=snap.wires,savedPower=snap.power;
  delete snap.wires;delete snap.power;
  delete p0.ammo;delete p0.weapon_detail;delete p0.combat;
  delete snap.hostiles[0].cover;
  const graceful4={wires:drawWires(),
    power:powerSummaryText(),
    weapon:weaponDetailText(p0),
    obj:objectNetworkHtml({x:1,y:1}),
    exp:expDetailHtml({id:99}),
    members:expPartyMembers({}).length,
    nodes:expNodes({}).length};
  renderSurvival();renderActs();
  graceful4.surv=document.getElementById('survival').innerHTML;
  graceful4.acts=document.getElementById('acts').innerHTML;
  window._inspTab='status';renderActs();
  snap.wires=savedWires;snap.power=savedPower;
  p0.ammo=3;p0.weapon_detail={ammo:3,quiver:12};
  p0.combat={ammo:3,quiver:12,cover:0.4};
  return {wireDrawn,survPower:survPower+survPowerDetail,powerText,lampInfo,wireCellInfo,
    archPower,bowActs,weaponText,hostileCoverInfo,expList4,
    drawn4,counts4,sent4,graceful4,p0id:p0.id,
    p1name:p1.name.split('（')[0],p0name:p0.name.split('（')[0],
    i18n:{wire:itemZh('wire'),arrow:itemZh('arrow')}};
})()`, sandbox);



// Touch input (2026-12-31): 1-finger drag pans without tap mis-fire,
// pinch zooms anchored at midpoint, tap within 10px selects, long-press
// opens the context menu, designate mode drag emulates the mouse.
const touchTest = vm.runInContext(`
  (() => {
    const cvEl = document.getElementById('c');
    const fire = (type, pts, changed) => {
      const ev = { touches: pts.map(([x, y], i) =>
          ({ clientX: x, clientY: y, identifier: i })),
        changedTouches: (changed || []).map(([x, y], i) =>
          ({ clientX: x, clientY: y, identifier: i })),
        preventDefault() {} };
      for (const fn of cvEl._ls[type] || []) fn(ev);
    };
    const out = {};
    // capture timers so long-press can be fired manually
    const timers = new Map(); let tid = 0;
    const realST = setTimeout, realCT = clearTimeout;
    setTimeout = (fn, ms) => { timers.set(++tid, { fn, ms }); return tid; };
    clearTimeout = id => timers.delete(id);
    try {
      // pan: drag 60px right at T=20 -> camX -3, follow cleared, no select
      bpMode = null; moveMode = null; sel = null; selSet = new Set();
      camX = 50; camY = 50; T = 20; follow = 1;
      fire('touchstart', [[800, 450]]);
      fire('touchmove', [[860, 450]]);
      out.panCamX = camX; out.panFollow = follow;
      fire('touchend', []);
      out.panNoSelect = sel === null;
      // tap within threshold on pawn 0 selects it
      const p0 = snap.pawns.find(p => p.alive && !p.away);
      p0.x = 20; p0.y = 20; // isolate from camp cluster
      camX = p0.x + 0.5; camY = p0.y + 0.5; T = 20; sel = null;
      fire('touchstart', [[800, 450]]);
      fire('touchmove', [[804, 453]]);   // 5px jitter: still a tap
      fire('touchend', []);
      out.tapSelects = sel === p0.id;
      // pinch: finger distance 100 -> 200 doubles T, midpoint anchored
      camX = 50; camY = 50; T = 20; follow = 1;
      fire('touchstart', [[750, 450], [850, 450]]);
      fire('touchmove', [[700, 450], [900, 450]]);
      out.pinchT = T; out.pinchCam = [camX, camY];
      fire('touchmove', [[650, 450], [950, 450]]);  // clamp at 48
      out.pinchClamp = T;
      fire('touchend', [[650, 450]]);   // lift one: pan continues, no jump
      const camAfterLift = camX;
      fire('touchmove', [[670, 450]]);
      out.liftPanDelta = camX - camAfterLift;
      fire('touchend', []);
      out.pinchNoSelect = sel === p0.id;
      // long-press on pawn: context menu opens, release does not select
      camX = p0.x + 0.5; camY = p0.y + 0.5; T = 20; sel = null;
      hideCtx();
      fire('touchstart', [[800, 450]]);
      const lp = [...timers.values()].find(t => t.ms === 500);
      out.longTimer = !!lp;
      if (lp) lp.fn();
      out.longMenu = document.getElementById('ctxmenu').style.display
        === 'block';
      fire('touchend', []);
      out.longNoSelect = sel === null;
      hideCtx();
      // designate mode: 1-finger drag drives designateDrag, not camera
      bpMode = 'designate:chop'; camX = 50; camY = 50; T = 20;
      fire('touchstart', [[800, 450]]);
      out.desigStart = !!designateDrag;
      fire('touchmove', [[860, 490]]);
      out.desigCam = camX;
      fire('touchend', []);
      out.desigDone = designateDrag === null;
      // T-WEB-26 iPad blueprint deploy: placement lives in cv.onclick,
      // touch mouse-mode must synth click (was mouseup only -> never
      // deployed). Capture posts; reset suppressClick (350ms timer is
      // captured, not fired, in this harness).
      const sent = []; const realPost = post;
      post = (pp, bb) => { sent.push([pp, bb]); return Promise.resolve(); };
      const tapMap = () => { suppressClick = false; camX = 50; camY = 50; T = 20;
        fire('touchstart', [[800, 450]]); fire('touchend', []); };
      bpMode = 'bed'; tapMap();
      out.bpTapPositionsOnly = sent.length === 0 && placeConfirmCell.x === 50 && placeConfirmCell.y === 50;
      confirmPlace();
      out.bpDeploy = sent.filter(([pp]) => pp === '/blueprint').length === 1
        && sent[0][1].structure === 'bed'
        && sent[0][1].x === 50 && sent[0][1].y === 50;
      // double-tap same cell deploys exactly once (Hu)
      tapMap(); confirmPlace();
      out.bpDoubleTapOnce = sent.filter(([pp]) => pp === '/blueprint').length === 1;
      // prefab + rotate icon button (iPad has no R key)
      cabinRot = 0; rotatePrefab();
      out.rotateBtn = cabinRot === 1;
      bpMode = 'prefab:cabin2'; sent.length = 0; window._lastPlace=null; tapMap(); confirmPlace();
      out.prefabDeploy = sent.length === 1 && sent[0][0] === '/blueprint'
        && sent[0][1].prefab === 'cabin2' && sent[0][1].rotation === 1;
      cabinRot = 0;
      // move mode tap deploys too
      bpMode = null; moveMode = { x: 1, y: 2 }; sent.length = 0; tapMap(); confirmPlace();
      out.moveDeploy = sent.length === 1 && sent[0][0] === '/move'
        && moveMode === null;
      // designate tap: mouseup posts once, synth click must not double
      bpMode = 'designate:chop'; sent.length = 0; tapMap();
      out.desigOnce = sent.filter(([pp]) => pp === '/designate').length === 1;
      // T-WEB-30 single tap (no drag) deploys at the tapped cell:
      // cam 50,50 T=20, tap (860,490) -> cell (53,52) exactly.
      bpMode = 'bed'; sent.length = 0; suppressClick = true;
      camX = 50; camY = 50; T = 20;
      fire('touchstart', [[860, 490]]);
      fire('touchend', [], [[860, 490]]); window._lastPlace=null; confirmPlace();
      out.bpTapCell = sent.length === 1 && sent[0][0] === '/blueprint'
        && sent[0][1].x === 53 && sent[0][1].y === 52
        && hoverCell.x === 53 && hoverCell.y === 52;
      // T-WEB-32 drag = preview only: release does NOT deploy,
      // hover preview follows to release cell (54,53), mode stays.
      sent.length = 0; suppressClick = false;
      fire('touchstart', [[800, 450]]);
      fire('touchmove', [[840, 470]]);
      out.bpDragPreview = hoverCell.x === 52 && hoverCell.y === 51;
      fire('touchend', [], [[880, 510]]);
      out.bpDragNoDeploy = sent.length === 0 && bpMode === 'bed'
        && hoverCell.x === 54 && hoverCell.y === 53;
      // T-WEB-45 (Hu): drag-positioning shows ✓/✕ locked to the
      // preview cell; ✕ cancels confirm only (mode+preview kept,
      // nothing deployed); ✓ deploys at the PREVIEW cell even if
      // hover has since moved elsewhere (never the tap cell).
      out.bpConfirmShown = placeConfirmCell
        && placeConfirmCell.x === 54 && placeConfirmCell.y === 53
        && document.getElementById('placeconfirm').style.display === 'flex';
      cancelPlaceConfirm();
      out.bpConfirmCancel = sent.length === 0 && bpMode === 'bed'
        && placeConfirmCell === null
        && document.getElementById('placeconfirm').style.display === 'none';
      suppressClick = false;
      fire('touchstart', [[800, 450]]);
      fire('touchmove', [[840, 470]]);
      fire('touchend', [], [[880, 510]]);   // preview locked (54,53)
      synthMouse('mousemove', { cx: 800, cy: 450 }); // T-WEB-62 hover locked, preview must not jump
      out.bpConfirmHoverMoved = hoverCell.x === 54 && hoverCell.y === 53
        && placeConfirmCell.x === 54 && placeConfirmCell.y === 53;
      confirmPlace();
      out.bpConfirmDeployPreviewCell = sent.length === 1
        && sent[0][0] === '/blueprint' && sent[0][1].structure === 'bed'
        && sent[0][1].x === 54 && sent[0][1].y === 53
        && placeConfirmCell === null;
      sent.length = 0; window._lastPlace = null;
      // tap (small displacement) after drag deploys at tapped cell
      suppressClick = false;
      fire('touchstart', [[882, 512]]);
      fire('touchmove', [[884, 513]]);
      fire('touchend', [], [[884, 513]]); confirmPlace();
      out.bpTapAfterDrag = sent.length === 1
        && sent[0][1].x === 54 && sent[0][1].y === 53;
      out.bpReleaseCell = out.bpDragNoDeploy && out.bpTapAfterDrag;
      // CSS/backing mismatch (canvas displayed at half size):
      // client (450,265) -> backing (900,530) -> cell (55,54).
      const realRect = cvEl.getBoundingClientRect;
      cvEl.getBoundingClientRect = () =>
        ({ left: 0, top: 0, width: 800, height: 450 });
      sent.length = 0; suppressClick = false;
      fire('touchstart', [[450, 265]]);
      fire('touchend', [], [[450, 265]]); window._lastPlace=null; confirmPlace();
      cvEl.getBoundingClientRect = realRect;
      out.bpScaledCell = sent.length === 1
        && sent[0][1].x === 55 && sent[0][1].y === 54;
      // T-WEB-61 trigger-point audit: entering placement closes the
      // arch panel that covered the map, follow off (confirm stable),
      // minimap rect positions instead of jumping, mouse release over
      // a panel still positions, startMove closes objpopup, confirm
      // position includes canvas rect offset.
      document.getElementById('archmenu').style.display = 'block';
      follow = 123; bpMode = null; camX = 50; camY = 50; T = 20;
      setBpMode('bed');
      out.bp61PanelClosed = bpMode === 'bed' && follow === null
        && document.getElementById('archmenu').style.display === 'none'
        && hoverCell.x === 50 && hoverCell.y === 50;
      suppressClick = false;
      fire('touchstart', [[1500, 80]]); // inside minimap rect
      fire('touchend', [], [[1500, 80]]);
      out.bp61MinimapPositions = camX === 50 && camY === 50
        && placeConfirmCell.x === 85 && placeConfirmCell.y === 31;
      camX = 50; camY = 50; placeMouseDown = true;
      placeMouseUp({ clientX: 860, clientY: 490 });
      out.bp61MouseRelease = placeConfirmCell.x === 53
        && placeConfirmCell.y === 52 && placeMouseDown === false;
      document.getElementById('objpopup').style.display = 'block';
      startMove(1, 2);
      out.bp61StartMove = moveMode.x === 1 && bpMode === null
        && document.getElementById('objpopup').style.display === 'none';
      moveMode = null; bpMode = 'bed'; placeConfirmCell = { x: 50, y: 50 };
      camX = 50; camY = 50;
      const pcEl = document.getElementById('placeconfirm');
      pcEl._pcPos = null;
      cvEl.getBoundingClientRect = () =>
        ({ left: 100, top: 50, width: 1600, height: 900 });
      syncPlaceConfirm();
      out.bp61ConfirmOffset = parseFloat(pcEl.style.left) === 851
        && parseFloat(pcEl.style.top) === 528;
      cvEl.getBoundingClientRect = realRect;
      hidePlaceConfirm();
      // T-WEB-62 preview jump on confirm: locked preview must not
      // follow hover toward the confirm button, and a stale
      // placeMouseDown + mouseup on the confirm button must not
      // reposition/deploy at the button cell.
      bpMode = 'bed'; camX = 50; camY = 50; T = 20;
      showPlaceConfirm({ x: 54, y: 53 });
      fire('mousemove', [[900, 500]]); // toward confirm button area
      out.bp62HoverLocked = hoverCell.x === 54 && hoverCell.y === 53
        && placeConfirmCell.x === 54 && placeConfirmCell.y === 53
        && previewCell().x === 54 && previewCell().y === 53;
      placeMouseDown = true; // stale from touch synth path
      placeMouseUp({ clientX: 900, clientY: 500,
        target: { closest: sel => sel === '#placeconfirm' ? {} : null } });
      out.bp62ConfirmNoReposition = placeConfirmCell.x === 54
        && placeConfirmCell.y === 53 && placeMouseDown === false;
      sent.length = 0; window._lastPlace = null;
      confirmPlace();
      out.bp62DeployLocked = sent.some(q => q[0] === '/blueprint'
        && q[1].x === 54 && q[1].y === 53);
      bpMode = null; hidePlaceConfirm();
      post = realPost;
      bpMode = null;
    } finally { setTimeout = realST; clearTimeout = realCT; }
    return out;
  })()
`, sandbox);

// Character select (T-UI-10) + assets-js split (T-WEB-01): 8 cards,
// preselect 3, confirm disabled at 2 and 4, random picks 3, confirm
// posts /new_game with pool-ordered ids, sprite follows char_index
// (legacy id fallback when absent), 128 char frames still loaded.
// Pages runs the prebuilt core WASM; if that binary predates
// character_pool (wasm32 target not installed locally, CI rebuilds
// it from source), feed the real snapshot's pool so the UI logic
// is still exercised. Server client uses its live pool as-is.
sandbox._fedPool = snap.character_pool;
const charSelTest = await vm.runInContext(`
  (async () => {
    const out = {};
    if (!charPool().length && window._fedPool)
      snap.character_pool = window._fedPool;
    const pool = charPool();
    out.pool = pool.length;
    window._sent = [];
    const realPostJson = postJson;
    postJson = async (p, b) => {
      window._sent.push([p, b]); return {ok: true}; };
    try {
      openCharSelect();
      const grid = document.getElementById('charselgrid').innerHTML;
      out.cards = (grid.match(/charSelToggle\\(/g) || []).length;
      out.cardName = grid.includes(pool[0].name);
      out.preselected = [...charSel];
      out.confirmEnabled =
        !document.getElementById('charselconfirm').disabled;
      charSelToggle(out.preselected[0]);
      out.disabledAt2 =
        document.getElementById('charselconfirm').disabled;
      out.hint2 = document.getElementById('charselhint').textContent;
      charSelToggle(pool[7].id);
      charSelToggle(pool[6].id);
      out.disabledAt4 =
        document.getElementById('charselconfirm').disabled;
      charSelRandom();
      out.randomOk = charSel.size === 3
        && [...charSel].every(id => pool.some(c => c.id === id));
      charSel = new Set([pool[6].id, pool[4].id, pool[2].id]);
      renderCharSelect();
      await confirmCharSelect();
      out.sent = window._sent;
      out.closed =
        document.getElementById('charselwin').style.display === 'none';
      const base = {species: 'Human', mood: 60, sleep: 80, alive: true};
      const imgSel = pawnSprite({...base, id: 0, char_index: 6}, false);
      out.spriteCharIndex = CHARFRAMES[6].includes(imgSel);
      const imgLegacy = pawnSprite({...base, id: 3}, false);
      out.spriteLegacyFallback = CHARFRAMES[3].includes(imgLegacy);
      out.frames128 = CHARFRAMES.length === 8
        && CHARFRAMES.flat().filter(Boolean).length === 184; // T-ART-09 +side x6
      out.tilesAssets = Object.keys(TILES).length === 7
        && Object.keys(ASSETS).length === 18
        && Object.keys(ANIMALFRAMES).length >= 6
        && FRAMES.chop.length === 4 && FRAMES.carry.length === 4
        && Object.keys(SPRITES).length === 4;
    } finally { postJson = realPostJson; }
    return out;
  })()
`, sandbox);

const popupTest = vm.runInContext(`(()=>{
  sel=snap.pawns[0].id;selSet=new Set([sel]);
  selObj={type:'terrain',x:44,y:44,kind:0};
  showObjPopup(44,44,400,300);renderObjInfo();renderObjActs();
  const el=document.getElementById('objpopup');
  const open=el.style.display==='block'
    && (document.getElementById('objtitle').textContent
      +document.getElementById('objinfo').innerHTML).includes('草地'); // T-WEB-106 title in header
  const nearClick=el.style.left==='414px'&&el.style.top==='314px';
  showObjPopup(44,44,1590,890);
  const clamped=parseInt(el.style.left)<=1600-320
    && parseInt(el.style.top)<=900-220;
  const pawnKept=sel===snap.pawns[0].id;
  closeObjPopup();
  return {open,nearClick,clamped,pawnKept,
    closed:el.style.display==='none',
    cleared:selObj===null
      && document.getElementById('objinfo').innerHTML==='' };
})()`, sandbox);

const histTest = vm.runInContext(`(()=>{
  feedHistory({event_details:[{tick:11,kind:'incident_fire',x:51,y:50,
    text:'火災測試事件'},{tick:12,kind:'built',text:'建成測試'}]});
  feedHistory({event_details:[{tick:11,kind:'incident_fire',x:51,y:50,
    text:'火災測試事件'}]});
  openHistory('events');
  const w=document.getElementById('historywin');
  const opened=w.style.display==='block';
  const evHtml=document.getElementById('histev').innerHTML;
  const dedup=(evHtml.match(/火災測試事件/g)||[]).length===1
    && evHtml.includes('建成測試') && evHtml.includes('focusCamera(51,50)');
  historyTab('decisions');
  const decHtml=document.getElementById('histdec').innerHTML;
  const decShown=document.getElementById('histdecisions').style.display==='block'
    && document.getElementById('histevents').style.display==='none'
    && decHtml.length>0;
  openHistory();
  const toggledClosed=w.style.display==='none';
  return {opened,dedup,decShown,toggledClosed};
})()`, sandbox);
const pickTest = vm.runInContext(`(()=>{
  const p0=snap.pawns[0], ox=p0.x, oy=p0.y;
  p0.x=44;p0.y=44;p0.away=false;
  snap.objects.push({x:44,y:44,kind:3});
  snap.blueprints.push({id:9999,x:44,y:44,structure:'wall_wood',
    needs:{plank:2},delivered:{},work_left:60,work_total:60,done:false});
  snap.items.push({id:9998,x:44,y:44,item:'wood',count:2});
  const stack=pickStack(44,44,44.5,44.5);
  const types=stack.map(c=>c.type);
  selectPick(stack[0],stack,44,44,400,300,false);
  const firstPawn=sel===p0.id;
  cyclePick();
  const secondBp=selObj&&selObj.type==='blueprint';
  const bpTitle=document.getElementById('objtitle').textContent;
  const bpCyc=document.getElementById('objcyc').textContent;
  const bpActs=document.getElementById('objacts').innerHTML;
  const bpInfo=document.getElementById('objinfo').innerHTML;
  cyclePick();
  const thirdObj=selObj&&selObj.type==='object';
  const acts=document.getElementById('objacts').innerHTML;
  if(!snap.ruins||!snap.ruins.length)
    snap.ruins=[{id:0,x:60,y:60,w:6,h:5,kind:'house',
      domain:'industry',charges:4,discovered:true}];
  const ruin=snap.ruins[0];
  let ruinActs='';
  if(ruin){selObj={type:'ruin',x:ruin.x+1,y:ruin.y+1,
    kind:ruin.kind,id:ruin.id};pickCycle=null;
    renderObjActs();renderObjInfo();
    ruinActs=document.getElementById('objacts').innerHTML
      +document.getElementById('objinfo').innerHTML;}
  p0.x=ox;p0.y=oy;
  snap.objects.pop();snap.blueprints.pop();snap.items.pop();
  pickCycle=null;closeObjPopup();
  return {types,firstPawn,secondBp,thirdObj,
    stackBtn:bpCyc.includes('同格'),bpTitle,bpCyc,bpActs,bpInfo,ruinActs};
})()`, sandbox);
// T-WEB-110 inspector tab is 行動; L3 off hides direction/AI items,
// L2 action/social/commander items stay. Pages: wiring strings only.
const actionTabTest = htmlPath.includes('pages') ? null
  : await vm.runInContext(`(async()=>{
    const p=snap.pawns[0];
    p.away=false;
    p.direction={goal:'優先取水補淨水',source:'l3',trigger:'manual',
      rationale:'mock direction (offline/fallback)',focus:'core:fetch_water'};
    p.direction_effect={status:'satiated',stock:8,target_stock:8};
    fetch=async()=>({json:async()=>snap});
    sel=p.id; selObj=null; window._inspTab='ai';
    aiSettings.enabled=false;
    await loop();
    const offInfo=document.getElementById('info').innerHTML;
    const offActs=document.getElementById('acts').innerHTML;
    aiSettings.enabled=true;
    await loop();
    const onInfo=document.getElementById('info').innerHTML;
    const onActs=document.getElementById('acts').innerHTML;
    aiSettings.enabled=false;
    return {offInfo,offActs,onInfo,onActs};
  })()`, sandbox);
const checks = [
  ['clock: HH:MM + phase + day resident, no tick/season/weather',
    /^\d{2}:\d{2} /.test(tick) && /(清晨|白天|黃昏|夜晚)/.test(tick)
    && /第 \d+ 天/.test(tick) && !/tick \d+/.test(tick)
    && !tick.includes('季') && !tick.includes('天氣：')
    && tickTitle.includes('天氣：')],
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
    p.direction && p.direction.focus) || pawnbar.includes('方向')||pawnbar.includes('取水')],
  ['social_log in snapshot', Array.isArray(snap.social_log)],
  ['speech/status/sprite-aspect helpers run',
    Math.abs(extra.ar1 - 49/128) < 1e-9 && extra.ar1 === extra.ar2],
  ['menu customization persists hide+order',
    extra.hidden.includes('debug')
    && extra.order.indexOf('ai') < extra.order.indexOf('work')
    && extra.menuHtml.includes('除錯') && !!extra.savedMenu
    && html.includes('menuwin') && html.includes('nuwa_menu_layout')],
  ['T-WEB-04 settings consolidated: one bottombar entry + tabs',
    (html.match(/<button[^>]*data-menu="settings"/g)||[]).length===1
    && !html.includes('data-menu="ai"')
    && !html.includes('data-menu="save"')
    && !html.includes('data-menu="seed"')
    && !html.includes('data-menu="tutorial"')
    && !html.includes('data-menu="debug"')
    && !html.includes('data-menu="menu"')
    && html.includes('id="settingswin"')
    && html.includes('openSettings()')
    && html.includes("['menu','選單','menuwin'")
    && html.includes("['ai','AI','aiwin'")
    && html.includes("['save','存檔','savewin'")
    && html.includes("['display','顯示'")],
  ['T-WEB-04 panels capped + bars above panels + touch targets',
    html.includes('max-height:calc(100dvh - 124px)')
    && html.includes('#survivalbar,#bottombar{z-index:30}')
    && html.includes('#bottombar button{min-height:44px')
    && html.includes('touch-action:manipulation')
    && html.includes("className='panelx'")],
  ['T-WEB-04 tap-not-swallowed: pointer freeze + outside close',
    html.includes('window._uiPointerDown')
    && html.includes("id==='pawnbar'||id==='trackerlines'))return")
    && html.includes('anyPanelOpen()')
    && html.includes('e.target===cv&&anyPanelOpen()')],
  ['T-WEB-04 minimap clear of inspector/events',
    html.includes('function minimapRect()')
    && html.includes('my:56')
    && html.includes('#inspector{top:122px;bottom:66px;left:10px')
    && html.includes('#events{max-height:118px}')],
  ['T-WEB-22 minimap top-right, alert badge below it',
    html.includes('mx:cv.width-mw-10,my:56')
    && html.includes('#events{top:176px;right:max(12px,env(safe-area-inset-right));width:min(250px,34vw);box-sizing:border-box;')],
  ['T-WEB-23/25 panels fully opaque (translucency removed, Hu)',
    html.includes('.hud{background:#F3ECE1}')
    && html.includes('#survivalbar,#bottombar{background:#2E2924}')
    && html.includes('#pawnbar button{background:#FBF6EC}')
    && html.includes("ctx.fillStyle='#2E2924';")
    && !html.includes('background:rgba(243,236,225,.9')
    && !html.includes('backdrop-filter:blur')
    && html.includes('ctx.globalAlpha=1;ctx.drawImage(window._mmCache.canvas')],
  ['T-WEB-25 WoW quest-tracker reminders: transparent, shadowed text',
    html.includes('id="trackerlines"')
    && html.includes('#events{top:176px;right:max(12px,env(safe-area-inset-right));width:min(250px,34vw);box-sizing:border-box; /* T-WEB-95 tracker not cut at right edge */background:transparent;border:0;box-shadow:none')
    && html.includes('#alertbadge{background:transparent;border:0;box-shadow:none;color:#FFD76A')
    && html.includes('.trackerline{color:#FFF8EC')
    && html.includes('text-shadow:0 1px 2px #000')
    && html.includes("setHtmlCached('trackerlines',trackerAll.slice(0,6)")
    && html.includes('pointer-events:none;overflow:visible')
    && html.includes('#trackerlines a{pointer-events:auto')],
  ['T-WEB-27 contrast vs Godot_spec s4/s9',
    html.includes('--ink-soft:#4A4238')
    && html.includes('button:hover{background:var(--vermillion-ink)!important')
    && !html.includes('background:var(--vermillion);color:var(--ink-on-dark)')
    && html.includes('.trackerline.warn{color:#FFD98A}')
    && html.includes('border-bottom:2px solid #9A7A52')
    && html.includes('border-top:2px solid #9A7A52')
    && !html.includes("background:${v<30?'var(--vermillion)'")
    && html.includes('#objinfo .objenv{border-top:1px dashed')], // T-WEB-106 env one line, no h4
  ['T-WEB-28 screenshot audit 2: chip text/settings contrast, gear-only equip, bubble placement',
    html.includes('#survivalbar .surv{color:#F0E8DC;background:#3A332C')
    && html.includes('#survivalbar .surv b{color:#F0E8DC}')
    && html.includes('#bottombar button[data-menu="settings"]{background:#FBF6EC;color:#3B322A')
    && html.includes('#inspector{background:#F3ECE1;color:#3B322A')
    && html.includes('#inspector .insptabs button.on{background:#9E3B28;color:#F0E8DC')
    && html.includes("window._inspTab==='gear'?weaponActsHtml(p):''")
    && html.includes("window._inspTab==='gear'?installBtns:''")
    && !html.includes('裝備/安裝按鈕在本分頁下方') // T-WEB-29 dedup
    && !html.includes("return inStock.length?inStock:Object.keys(WEAPON_ZH)")
    && !html.includes("nm!==id?' ('+id+')'")
    && html.includes('class="equipbtn"')
    && html.includes('庫存無其他可裝備武器')
    && html.includes('const cands=[[bx,by]')
    && html.includes('if(!placed){ctx.restore();return;}')
    && html.includes('_bubbleCount||0)+1)>3')],
  ['T-WEB-29 full-UI dedup audit + debug embedded in settings',
    !html.includes('Debug console（決策反查）')
    && html.includes('class="hud embedded" id="debugwin"')
    && !html.includes("'charselwin','debugwin'")
    && !html.includes('id="matalert"') && !html.includes('<pre id="ev">')
    && !html.includes('AI 原始回應')
    && !html.includes('全體庫存：')
    && !html.includes('全聚落水缸：')
    && !html.includes('敵對細節')
    && !html.includes("['chop','指定砍樹']")
    && html.includes("['maintain','指定維修保養']")
    && html.includes('el.innerHTML=(ms.length?') // missions no leader dup
    && !html.includes('組成見下方資源清單') // T-WEB-33 chip detail only
    && html.includes('function objEnvHtml(o)')], // T-WEB-106 env one-liner
  ['T-WEB-24 screenshot audit: inspector/reason/touch/bubble/minimap/brand/contrast',
    html.includes('#inspector{width:min(220px,24vw);top:96px;bottom:auto;max-height:calc(100dvh - 170px);background:#F3ECE1')
    && html.includes("b.textContent=c?'▸ 展開':'收合'")
    && html.includes("food_shortage:'食物不足'")
    && html.includes('function reasonZh(r)')
    && html.includes('reasonZh(a.reason)')
    && !html.includes("理由：'+a.reason")
    && html.includes('const IS_TOUCH=')
    && html.includes('const IS_TOUCH=') // T-WEB-29: controls hint only in settings
    && html.includes('zone={x:mm.mx-14-ox')
    && html.includes('bx=cx-w-T*0.3')
    && html.includes('mx:cv.width-mw-10,my:56')
    && !html.includes('<span class="brand">Nuwa')
    && html.includes('<b>Nuwa（女媧）</b> <span id="ver"')
    && html.includes('#pawnbar{background:#F3ECE1}')
    && html.includes('#alertbadge{background:transparent')],
  ['T-WEB-05 inspector compact/collapsible/exclusive',
    html.includes('width:min(300px,32vw)')
    && !html.includes('min(360px,38vw)')
    && html.includes('#inspector.collapsed #inspbody{display:none}')
    && html.includes('function toggleInsp()')
    && html.includes('function openInspector()')
    && html.includes("if(except!=='inspector')setInspCollapsed(true)")
    && html.includes('id="insptoggle"')],
  ['T-WEB-06 left/right HUD balance',
    html.includes('#inspector{top:122px;bottom:66px;left:10px;width:min(300px,32vw)')
    && html.includes('#topbar{top:346px;bottom:66px;right:10px')
    && html.includes('#events{top:58px;right:10px')
        && html.includes('mx:cv.width-mw-10,my:56')],
  ['T-WEB-07 terrain/object info is click popup, no resident bar',
    !html.includes('terraininfo')
    && html.includes('id="objpopup"')
    && html.includes('id="objpopupx" onclick="closeObjPopup(true)"')
    && html.includes('#objpopup{display:none;z-index:18;width:min(320px,92vw)')
    && html.includes('function showObjPopup(x,y,sx,sy)')
    && html.includes('function closeObjPopup(resetCycle)')
    && html.includes("document.getElementById('objinfo')")
    && html.includes("document.getElementById('objacts')")
    && html.includes('pickCycle=null;closeObjPopup();') // T-WEB-103 cycle past last closes
    && html.includes('if(selObj||selHostile!=null){closeObjPopup();return;}')
    && popupTest.open && popupTest.nearClick && popupTest.clamped
    && popupTest.closed && popupTest.cleared
    && popupTest.pawnKept],
  ['T-WEB-07 pawnbar compact single row',
    html.includes('width:76px;height:44px')
    && !html.includes('width:92px;height:64px')
    && html.includes('#pawnbar .pname{font-size:12px')
    && html.includes('#pawnbar small{font-size:10px')
    && html.includes('#inspector{top:122px;bottom:66px;left:10px')],
  ['T-WEB-08 new game in settings game tab, not bottombar',
    !html.includes('id="bottombar"><button onclick="openCharSelect()"')
    && !/id="bottombar">[^<]*<button[^>]*>新聚落/.test(html)
    && html.includes("['game','遊戲',null,null]")
    && html.includes('id="gametab"')
    && html.includes('onclick="confirmNewGame()">新聚落（選人重新開始）')
    && html.includes("uiConfirm('開始新聚落？")
    && html.includes('function confirmNewGame()')
    && (html.match(/openCharSelect\(\)/g)||[]).length===2],
  ['T-WEB-09 review: panel exclusivity all openers + Esc closes panels',
    html.includes("toggleWin('workwin',renderWork)")
    && html.includes("toggleWin('research',()=>renderResearch(true))")
    && html.includes("closePanels('archmenu')")
    && html.includes("closePanels('syswin')")
    && html.includes("closePanels('missionwin')")
    && html.includes("closePanels('expeditionwin')")
    && html.includes("closePanels('prodwin')")
    && html.includes("closePanels('dialoguewin')")
    && html.includes("closePanels('charselwin')")
    && html.includes('if(anyPanelOpen()){closePanels();return;}')
    && html.includes("openSystems('animals',true)")],
  ['T-WEB-09 review: embedded settings panels do not lock map taps',
    html.includes("!el.classList.contains('embedded')")
    && html.includes('if(window._uiPointerDown)return false;')],
  ['T-WEB-09 review: resident panels fit/collapse/hide when empty',
    html.includes('#topbar{top:44px;left:10px;right:auto;bottom:auto;width:min(300px,88vw)')
    && html.includes('class="hud collapsed" id="inspector"')
    && html.includes('window._inspCollapsed=true')
    && html.includes("document.getElementById('events').style.display=")
    && !html.includes('max-height:88vh') && !html.includes('max-height:92vh')],
  ['T-WEB-09 review: sticky ends, ctxmenu cap, charsel footer, tutorial centered',
    html.includes('#bottombar button[data-menu="settings"]{position:sticky')
    && html.includes('#ctxmenu{max-height:calc(100dvh - 124px)')
    && html.includes('class="charsel-actions"')
    && html.includes('#tutorialwin{left:50%!important')
    && html.includes("let settingsTabCur='game';")],
  ['T-WEB-09 map visibility: compact resident HUD',
    html.includes('#inspector{width:min(260px,28vw);top:104px;bottom:108px}')
    && html.includes('#events{width:min(260px,28vw);max-height:84px;top:44px')
    && html.includes('#pawnbar button{width:64px;height:38px')
    && html.includes('#survivalbar{min-height:30px')
    && html.includes('#bottombar button{min-height:40px')
    && html.includes('const mw=110')
    && html.includes('#objpopup{width:min(280px,88vw)')],
  ['T-WEB-09 map visibility: stock collapsed default + bubble de-stack',
    html.includes('id="stockbtn" onclick="toggleStock(this)"')
    && html.includes('#topbar{display:none;z-index:18}')
    && html.includes('#inspector.collapsed{display:none}')
    && html.includes('window._bubbleRects=[];window._bubbleCount=0;')
    && html.includes('_bubbleCount=(window._bubbleCount||0)+1)>3')
    && html.includes('lines.length>2')],
  ['23-frame character sprites (incl. work_back + side T-ART-09) + walk/blink/expression selection',
    html.includes('CHARFRAMES') && html.includes('pawnFrameName')
    && html.includes("'walk1'") && html.includes("'blink'")
    && html.includes("'sleep'") && html.includes('FRAME_FALLBACK')
    && !html.includes('ctx.rotate(Math.PI/2)')],
  ['eat/attack/downed/sit frame selection (Godot-aligned)',
    diffTest.frameSel],
  ['snapshot diff merge + stale base rejected',
    diffTest.ok && diffTest.stale && html.includes('applySnapDiff')],
  ['all 184 character frames loaded from assets-js (incl. work_back + side T-ART-09)',
    diffTest.frames],
  ['version badge from snapshot/placeholder, not hand-bumped',
    html.includes('__NUWA_VERSION__') && !html.includes("VERSION='fbaa898'")
    && typeof snap.version === 'string' && snap.version.length > 0],
  ['no squash/bob deformation left',
    !html.includes('face*1.06') && !html.includes('ph*0.82')
    && !html.includes('bob=')],
  ['survival top bar shows drink at zero + alerts',
    surv.survHtml.includes('飲水') && surv.survHtml.includes('<b>0</b>')
    && surv.survHtml.includes('crit') && surv.survHtml.includes('人口')
    && surv.survHtml.includes('電力') && html.includes('survivalbar')],
  ['resource popup: secondary + other stock, topbar slim',
    surv.resHtml.includes('鋸子') && surv.resHtml.includes('保存食物')
    && surv.resHtml.includes('生水') && !surv.survHtml.includes('保存食物 <b>')
    && !surv.survHtml.includes('木材 <b>')],
  ['T-WEB-10 chip details: all chips hover/click detail',
    html.includes('showChipDetail') && html.includes('chipdetail')
    && surv.survHtml.includes('showChipDetail')],
  ['T-WEB-31 resource popup avoids minimap, zero stock hidden, sections split',
    html.includes('#topbar{top:44px;left:10px;right:auto')
    && html.includes('#chipdetail:not(:empty)')
    && !html.includes('<h4>所有資源</h4>') // T-WEB-53 no duplicate title
    && html.includes('parseFloat(v)>0') // T-WEB-34 zero hidden
    && !surv.resHtml.includes('所有資源')
    && !/保存食物 0/.test(surv.resHtml) && !/木板 0/.test(surv.resHtml)],
  ['T-WEB-33 chip detail only that resource, list only via 資源 entry',
    html.includes("r.style.display='none'")
    && html.includes("if(r)r.style.display='';")
    && !html.includes('組成見下方資源清單')
    && !html.includes('生水／水缸見下方資源清單')],
  ['T-WEB-31 blueprint shortage aggregated, no per-cell warning badge',
    !html.includes('corner badge, off label')
    && html.includes('matAgg') && html.includes('aggregated per item')],
  ['T-WEB-34 all-resources menu category tabs, zero hidden',
    html.includes('RES_CATS') && html.includes('setResTab')
    && surv.resHtml.includes('restab') && surv.resHtml.includes('全部')
    && surv.resHtml.includes('食物') && surv.resHtml.includes('工具')
    && !/木板 0/.test(surv.resHtml)],
  ['T-WEB-35 chip detail/resource menu anchored below chip',
    html.includes('function anchorBelow(el,btn)')
    && html.includes('r.bottom+6')
    && html.includes("showChipDetail('${key}',this)")
    && html.includes('anchorBelow(el,btn)')],
  ['T-WEB-36 mouse hover tooltip instant below cursor, click retained',
    html.includes('id="chiptip"') && html.includes('function chipTip(key,ev)')
    && html.includes("onmouseenter=\"chipTip('${key}',event)\"")
    && html.includes('onmousemove="chipTipMove(event)"')
    && html.includes('onmouseleave="chipTipHide()"')
    && html.includes('ev.clientY+18') && html.includes('pointer-events:none')
    && html.includes("showChipDetail('${key}',this)")],
  ['T-WEB-37 wall never full tile (was 0.68 band)',
    !html.includes('const a=0.16,b=0.84')],
  ['T-WEB-38 wall thickness by material wood .30/metal .40/stone .50',
    html.includes('const th={wood:0.34,metal:0.42,stone:0.52}[mat]||0.34')
    && html.includes('const vx=ix>0?0')],
  ['T-WEB-39 blueprint colour+icon, label hover/select only; caravan pill avoids blueprint',
    html.includes('BP_STYLE') && html.includes('showLabel')
    && html.includes('bpNear') && html.includes("drawMapLabel('商隊',cx")],
  ['T-WEB-40 sleep aspect no squash; cedar sprite, bamboo muted',
    html.includes('let len=maxLen,wid=len*ar') && !html.includes('wid=len/ar')
    && html.includes("cedar:'pine'") && html.includes('#4a6b3a')],
  ['T-WEB-41 caravan merchant+pack animal, no lone camel',
    html.includes('function drawCaravan(c)')
    && html.includes('SPRITES.male')
    && html.includes('fn:()=>drawCaravan(c)')
    && !html.includes('駱駝')],
  ['T-WEB-102 pack donkey full size with strapped cargo, not small goat+floating crates',
    html.includes('OBJSPRITES.caravan') && html.includes('const s=T*1.65')
    && html.includes('panniers hang on the flanks')
    && html.includes('fx>=c.x-1.0&&fx<=c.x+1.9')
    && html.includes('full-size pack')],
  ['T-WEB-42 sleep presentation: bed-aligned blanket+Zzz, core-arrived lying',
    html.includes('blanket sheet over lower body (T-WEB-57), bed only')
    && html.includes("ctx.fillText('Z',cx+bedW*0.32")
    && html.includes('core pawn on the bed = lying')
    && html.includes('Zzz replaces icon/bubble')
    && html.includes('const bedW=T*(bag?1.18:1.15), bedH=T*(bag?1.85:1.55)')],
  ['T-WEB-43 door thin panel wall-aligned; popup data-only, desc in help',
    html.includes('function drawDoor(x,y,wallSet)')
    && html.includes('const th=T*0.14, len=T*0.82')
    && html.includes('drawDoor(x,y,wallSet)')
    && html.includes('popup = data only')
    && !html.includes('<div>${desc}</div>')
    && html.includes('function renderHelpList()')
    && html.includes("sec('物件說明',OBJ_INFO)")],
  ['T-WEB-44/49 river dual-grid (T-WEB-111 supersedes contour field), no per-tile water',
    html.includes('function stampDualGrid(')
    && html.includes('function dualShapes(water)')
    && html.includes('FULL dual-grid')
    && !html.includes('function drawWaterTile')
    && !html.includes('function waterPath')],
  ['T-CORE-10 wasm cache-bust by VERSION (no stale core)',
    !html.includes("fetch('nuwa_core.wasm')")
    && (!html.includes('nuwa_core.wasm')
      || html.includes("nuwa_core.wasm?v='+encodeURIComponent(VERSION)"))],
  ['T-WEB-11 no world seed in topbar/pop detail (settings seed tab only)',
    !html.includes("'<br>種子 '+String(snap.share_code")
    && !surv.survHtml.includes('種子')
    && html.includes("['seed','種子','seedwin'")],
  ['T-WEB-12 history panel: events+decisions, no placeholder',
    !html.includes("alert(I18N.menu.history")
    && html.includes('id="historywin"')
    && html.includes('onclick="openHistory()" data-menu="history"')
    && html.includes("openHistory('events')")
    && html.includes('function feedHistory(snap)')
    && html.includes('function renderHistory()')
    && html.includes("'historywin']")],
  ['T-WEB-12 history functional: open/dedup/decisions/toggle',
    histTest.opened && histTest.dedup && histTest.decShown
    && histTest.toggledClosed],
  ['T-WEB-12 bottombar groups build/manage/world (submenu since T-WEB-17)',
    html.includes('class="menugroup" data-group="build"')
    && html.includes('class="menugroup" data-group="manage"')
    && html.includes('class="menugroup" data-group="world"')
    && html.includes('const MENU_GROUPS={architect:')
    && html.includes('bar.querySelector(') && html.includes('[data-submenu=')],
  ['T-WEB-12 events resident -> alert badge only',
    html.includes('id="alertbadge"')
    && !html.includes('id="alertcount"') // T-WEB-29: tracker lines are the alert display
    && html.includes("document.getElementById('events').style.display=alertN?'block':'none'")
    && html.includes('#events{width:auto;max-height:none')
    && html.includes('#pawnbar{max-width:calc(100vw - 170px)}')],
  ['T-WEB-14 clock in topbar right, no bottom clockbar',
    html.includes('#clockbar{margin-left:auto')
    && !html.includes('#clockbar{bottom:')
    && html.indexOf('id="clockbar"') > html.indexOf('id="survivalbar"')
    && html.indexOf('id="clockbar"') < html.indexOf('id="topbar"')
    && html.includes('data-speed="6"')],
  ['T-WEB-15 no player-visible tick (debug excepted)',
    html.includes('function fmtDayTime(t)') && html.includes('function fmtDur(t)')
    && !html.includes('期限 tick') && !html.includes('預計 第')
    && !html.includes('到期 tick') && !html.includes('商隊停留至 tick')
    && !html.includes("'<div>t'+e.tick")],
  ['T-UI-11 canonical settings tabs game/display/audio/controls/ai/save/seed/tutorial/menu/debug',
    html.includes("['game','遊戲'") && html.includes("['display','顯示'")
    && !html.includes("['audio','音效'") && html.includes("['controls','操作'")
    && html.includes("['menu','選單'") && !html.includes('id="audiotab"')
    && html.includes('id="controlstab"')
    && html.indexOf("['game','遊戲'") < html.indexOf("['display','顯示'")
    && html.indexOf("['controls','操作'") < html.indexOf("['ai','AI'")],
  ['T-WEB-17 bottombar slim: 4 resident buttons, group submenus',
    (html.match(/data-groupbtn=/g)||[]).length===3
    && html.includes('建造 ▾') && html.includes('管理 ▾')
    && html.includes('世界 ▾')
    && html.includes('data-submenu="build"')
    && html.includes('data-submenu="manage"')
    && html.includes('data-submenu="world"')
    && html.includes('function toggleSubmenu(g,ev)')
    && html.includes('function closeSubmenus()')
    && html.includes('.menugroup.open .submenu{display:flex}')
    && html.includes('#bottombar{justify-content:center;overflow:visible}')
    && !html.includes('menugrouplabel">建造')
    && html.indexOf('data-menu="settings">設定')>html.indexOf('data-submenu="world"')],
  ['T-WEB-19 orders first layer: frequent designations resident icon buttons',
    (html.match(/data-order=/g)||[]).length===10
    && html.includes('class="orderbar"')
    && html.includes('data-order="chop"') && html.includes('data-order="gather"')
    && html.includes('data-order="mine"') && html.includes('data-order="fetch_water"')
    && html.includes('data-order="haul"') && html.includes('data-order="demolish"')
    && html.includes('data-order="cancel"')
    && html.includes("setBpMode('designate:chop',this)")
    && html.includes('function syncOrderBtns()')
    && html.includes('#bottombar .orderbtn.sel')
    && html.indexOf('class="orderbar"')<html.indexOf('data-groupbtn="build"')
    && (html.match(/data-groupbtn=/g)||[]).length===3],
  ['T-WEB-20 other stock/tools hidden by default, click resource expands',
    html.includes('#topbar{display:none')
    && html.includes('function toggleStock(btn)')
    && html.includes('id="resources"')
    && html.indexOf('id="resources"')>html.indexOf('id="topbar"')],
  ['T-WEB-21 tutorial not resident: auto once, localStorage seen, settings only after',
    html.includes("localStorage.getItem(\n 'nuwa_tutorial_seen')")
    && html.includes('if(tutSeen())return;')
    && html.includes('function closeTutorial(){window._tutClosed=true;tutMarkSeen();')
    && html.includes("if(op==='skip')tutMarkSeen();")
    && html.includes('onclick="openTutorial()"')],
  ['T-WEB-18 AI/debug entries only in settings tabs',
    !html.includes('data-menu="ai"') && !html.includes('data-menu="debug"')
    && html.includes("['ai','AI','aiwin'")
    && html.includes("['debug','除錯','debugwin'")],
  ['T-WEB-16 popup two sections: selected item + terrain/env',
    html.includes('class="objsel"') && html.includes('<div id="objacts"></div><div id="objinfo">')],
  ['T-WEB-46 topbar clock HH:MM+phase+day, no sun track on minimap',
    html.includes("tickEl.textContent=clock+' '+(PHASE_ZH[di.phase]")
    && !html.includes('sun/moon track')
    && html.includes('#clockbar #tick{font-weight:700;font-size:15px')],
  ['T-WEB-47 no room/blueprint name labels on map, name in popup only',
    !html.includes('drawRooms')
    && html.includes('ROOM_ZH[room.label_key]')
    && html.includes('snap.rooms||[]).find(r=>o.x>=r.x')],
  ['T-WEB-48 no emoji/tick/coords, square buttons, sand bank blob',
    !/[\u{1F000}-\u{1FAFF}\u26A0\u26A1\u2600\u263E\u2B00-\u2BFF]/u.test(html)
    && html.includes('humanizeEventText')
    && !html.includes('(${i.x},${i.y}) 點此跳轉')
    && !html.includes('border-radius:999px') && !html.includes('border-radius:50%')
    && html.includes('--radius-sm:4px')
    && html.includes('drawDualGridTerrain();')
    && html.includes("split('·')[0]")
    && html.includes('if(!text)return;')],
  ['T-WEB-49 river dual-grid depth bands (T-WEB-111)',
    html.includes('dualKernel')
    && html.includes('[6,\'#3d5a6e\',\'#55788c\',\'#2e4759\']')
    && html.includes('drawWaterFx()')
    && html.includes('tc 5/6 water: drawn by dual-grid terrain')],
  ['T-WEB-56 style unified: growing frame no per-cell text, crop stage sprites, facility scale',
    html.includes('T-WEB-56: frame + furrows only, no per-cell text')
    && !html.includes("fillText('種'")
    && html.includes('T-WEB-56 crop stage sprites')
    && html.includes("CROPSPRITES[(c.crop||'potato')+'_'+stage]")
    && html.includes('const stage=g<0.25?0:g<0.55?1:g<0.9?2:3;')
    && html.includes('const s=T*(OBJ_SCALE[t]||1.14); // T-WEB-56')
    && html.includes('T-WEB-56 angular faceted rocks, not round balls')],
  ['T-WEB-57 blanket sheet shape + wall corner L-shape no bulge',
    html.includes('blanket sheet over lower body (T-WEB-57), bed only')
    && html.includes('const blY=sy+len*0.52')
    && html.includes('quilted bag shell')
    && html.includes('continuous through corner')
    && !html.includes('arms.push(corner)')],
  ['T-WEB-55 wall top runs + furniture grounding shadow',
    html.includes('top face inset on exposed sides')
    && html.includes('3x3 subdivision')
    && html.includes('T-WEB-55 grounding')
    && html.includes('const botpad=0.042, baseY=y*T+T*0.97;')
    && html.includes('ctx.drawImage(img,x*T+T/2-s/2,baseY-s*(1-botpad),s,s);')
    && html.includes("ctx.fillStyle='rgba(0,0,0,0.38)';")],
  ['T-WEB-58 resource tab no top strip, sel washi light bold',
    html.includes('.restab.sel,.restab.sel:hover{background:#F3ECE1!important;color:#3B322A!important;border-color:#5A4A3A;font-weight:700;outline:0}')
    && !html.includes('box-shadow:inset 0 3px 0 #C85A44')],
  ['T-WEB-54 close buttons small, resource tab sel same hover/non-hover',
    html.includes('.panelx,#objpopupx,#stocktoggle{flex:none;width:28px;height:28px')
    && !html.includes('float:right') // T-WEB-107 no floated close buttons
    && !html.includes('#objpopupx{float:right;min-width:44px')
    && html.includes('.restab.sel,.restab.sel:hover{background:#F3ECE1!important;color:#3B322A!important')
    && html.includes('.restab:hover{background:#E7DCC8!important;color:#4A4238!important')
    && html.includes('outline:0}')],
  ['T-WEB-53 screenshot audit: popup dup move/close, resource title, trend, bubble panels',
    html.includes('id="objpopupx" onclick="closeObjPopup(true)" title="關閉" aria-label="關閉"></button>')
    && !html.includes("extra='<div>'+TERRAIN_INFO[o.kind].move")
    && !html.includes('<h4>所有資源</h4>')
    && !surv.resHtml.includes('所有資源')
    && html.includes('window._stockTrendAll=(window._stockPrev&&window._stockPrev.all)||null')
    && html.includes('const prevAll=window._stockTrendAll||{};')
    && html.includes('panelRects.some(r=>qx+ox<r.right+4')],
  ['T-WEB-52 facility PNG sprites + wall/floor alignment',
    html.includes('assets-js/obj-sprites.js') && html.includes('OBJ_KIND={')
    && html.includes('drawObjSprite(x,y,t)') && html.includes('objOverlay(x,y,t,o')
    && html.includes('function floorUnderlay(x,y,th)')
    && (html.match(/floorUnderlay\(x,y,/g)||[]).length>=2
    && ['wash_basin','shower','toilet','sandbag','trap','turret','workbench']
      .every(n=>html.includes(n))],
  ['T-ART-04 first-month facility sprites 34-41 packed',
    (()=>{const o=fs.readFileSync(new URL('./assets-js/obj-sprites.js',import.meta.url),'utf8');
      return ['cooler','passive_cooler','vent','drying_rack','hydroponics','tent','auto_door','machining_bench']
        .every(n=>o.includes("OBJSPRITES['"+n+"']")&&html.includes("'"+n+"'"));})()],
  ['T-ART-05 object proportion audit scales',
    html.includes('39:2.35') && html.includes('3:1.85') && html.includes('29:1.85')
    && html.includes('10:0.95') && html.includes('T-ART-05 proportion audit')],
  ['T-WEB-63 all objects/animals/ruins selectable',
    html.includes("39:{name:'帳篷'") && html.includes("type:'ruin'")
    && html.includes("type:'animal'") && html.includes('visual bounds: every object selectable')],
  ['T-WEB-64 caravan selectable popup + trade entry',
    html.includes('function pickCaravan') && html.includes("type:'caravan'")
    && html.includes("openSystems(\\'trade\\',true)") && html.includes('前往營地中')], // T-WEB-106 short status
  ['T-WEB-65 sleeping bag rotated, sleeper lies in bag rect',
    html.includes('19:2.0') && html.includes('bag?1.18:1.15')
    && html.includes('bag?1.85:1.55') && html.includes('head inset on pillow')],
  ['T-WEB-66 wall corner plank mitre, grain per run',
    html.includes('mitre across the corner block') && html.includes('clipRun(hRun,true)')
    && html.includes('clipRun(vRun,false)') && html.includes('continuous through corner')],
  ['T-CORE-15 snow terrain code 7 surface + shore',
    html.includes("7:{name:'雪地'") && html.includes('tc===7')
    && html.includes("snap.map_type==='snow'") && html.includes('7:0.15')],
  ['T-WEB-51 resource panel tab strip + table name/qty/trend',
    html.includes('class="restable"') && html.includes('<th>名稱</th>')
    && html.includes('<th class="num">數量</th>') && html.includes('<th class="num">趨勢</th>')
    && html.includes('role="tablist"') && html.includes('aria-selected')
    && surv.resHtml.includes('restable') && surv.resHtml.includes('<table')
    && surv.resHtml.includes('<tbody>') && !surv.resHtml.includes('<br>')],
  ['T-WEB-50 topbar close box labelled, closes not resource list',
    html.includes('id="stocktoggle" onclick="closeTopbar()"')
    && html.includes('aria-label="關閉"></button>')
    && !html.includes('id="stocktoggle" onclick="toggleStock()"')
    && html.includes('function closeTopbar()')
    && html.includes("tt.textContent='資源'")],
  ['T-WEB-13 clock hover detail: season/weather in title only',
    html.includes('PHASE_ICON') && html.includes('tickEl.title=')
    && !html.includes("'　tick '+snap.tick")
    && /季第\d+天/.test(tickTitle)],
  ['pawn cards fixed size + ellipsis',
    html.includes('width:76px;height:44px')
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
    waterUi.deepInfo.includes('深水') && waterUi.deepInfo.includes('取水：生水')
    && waterUi.deepActs.includes('取水')
    && html.includes('data-order="fetch_water"')],
  ['production blockage alerts rendered',
    Array.isArray(snap.material_alerts)
    && html.includes('生產阻塞') && html.includes('bill_station')],
  ['raw water in resource popup, not topbar',
    surv.resHtml.includes('生水') && !surv.survHtml.includes('生水 <b>')],
  ['commander dialogue window + coverage in snapshot',
    Array.isArray(snap.player_dialogue)
    && snap.pawns.every(p => 'comm_coverage' in p
      && 'player_trust' in p)
    && html.includes('dialoguewin') && html.includes('指揮官對話')
    && html.includes('openDialogue')],
  ['layer order: low furniture, decor y-sort, bubble overlay',
    html.includes('[3,19,9,10,11,42].includes(t)?0.45')
    && !html.includes('y:1e9')
    && html.includes('overlayDraws.forEach')
    && html.includes('postDraws.forEach')],
  ['water tank card level (total in resources, T-WEB-29)',
    tankSaveUi.tankInfo.includes('水缸')
    && tankSaveUi.tankInfo.includes('30') && tankSaveUi.tankInfo.includes('50')
    && !tankSaveUi.tankInfo.includes('總容量')
    && !tankSaveUi.surv2.includes('水缸 <b>')||tankSaveUi.surv2.includes('水缸 30/50') && tankSaveUi.surv2.includes('水缸 30/50')
    && html.includes('drawWaterTank') && html.includes('stored_item')],
  ['save system UI + snapshot save block',
    !!tankSaveUi.saveMode && !!tankSaveUi.saveAutosave
    && tankSaveUi.savePop > 0
    && html.includes('savewin') && html.includes('openSave')
    && html.includes('鐵人') && html.includes('自動存檔')
    && html.includes('匯出') && html.includes('匯入')
    && (html.includes("postJson('/save'") || html.includes('nuwa_save_'))],
  ['sleeping bag card + maintain + mood/focus/incident UI',
    extraUi.bagInfo.includes('睡袋') && extraUi.bagActs.includes('維修')
    && extraUi.camOk && extraUi.moodSources > 0
    && extraUi.indoor === 'boolean'
    && extraUi.prefabs.includes('workshop')
    && html.includes('心情來源') && html.includes('社交焦點')
    && html.includes('focusCamera') && html.includes('工作間')],
  ['physical power snapshot + cards + outage UI',
    !!powerResearchUi.power
    && powerResearchUi.power.solar_panels >= 1
    && powerResearchUi.power.batteries >= 1
    && powerResearchUi.power.cap >= 200
    && powerResearchUi.survP.includes('電力')
    && powerResearchUi.solarInfo.includes('太陽能板')
    && powerResearchUi.batteryInfo.includes('電池')
    && html.includes('drawSolarPanel') && html.includes('drawWindTurbine')
    && html.includes('drawWoodGenerator') && html.includes('drawBattery')
    && html.includes('drawRelay') && html.includes('停電')],
  ['RW research tree defs/prereqs/unlocks + locked UI',
    powerResearchUi.researchDefs.length >= 8
    && powerResearchUi.researchDefs.some(d=>d.id==='relay_network'
      && d.prereqs.includes('comms_terminal'))
    && powerResearchUi.techHtml.includes('基礎電力')
    && powerResearchUi.techHtml.includes('前置')
    && powerResearchUi.techHtml.includes('解鎖')
    && powerResearchUi.blueprintDefs.some(d=>d.structure==='solar_panel'
      && d.required_tech==='solar_power')
    && powerResearchUi.recipes.some(r=>r.id==='make_medicine'
      && r.required_tech==='basic_medicine')
    && html.includes('renderResearch') && html.includes('需研究')],
  ['commander missions + social capital + autoload UI',
    missionUi.missionHtml.includes('建造可住 4 人的房子')
    && !missionUi.missionHtml.includes('組長（') // leader in factions only
    && missionUi.missionHtml.includes('獎勵信任')
    && html.includes('missionwin') && html.includes('openMissions')
    && html.includes('建造四個工作間的工作室')
    && html.includes('leaderHtml') && html.includes('factionZh')
    && html.includes("segSet('saveautosave'")
    && (html.includes('autoloaded save slot')
      || html.includes('missionApi'))],
  ['camera centred on camp', (Math.abs(state.camX - (snap.w/2+0.5)) <= 2 && Math.abs(state.camY - (snap.h/2+0.5)) <= 2) || htmlPath.includes('pages')],
  ['washi design tokens, dark theme gone',
    ['--washi:#F3ECE1', '--charcoal:#2E2924', '--wood:#5A4A3A',
     '--vermillion:#C85A44', '--moss:#6B8E63', '--ink:#3B322A',
     '--ink-on-dark:#F0E8DC', '--border:2px solid var(--wood)',
     'border:var(--border)', 'border-radius:var(--radius-lg)']
      .every(t => html.includes(t))
    && !html.includes('rgba(16,20,24')
    && !html.includes('background:#2a2e33')],
  ['weather text + fallback in clock bar',
    weatherUi.wt[0] === '天氣：—' && weatherUi.wt[1] === '天氣：—'
    && weatherUi.wt[2].includes('雨') && weatherUi.wt[2].includes('12.3°C')
    && weatherUi.wt[3].includes('雪') && weatherUi.wt[3].includes('-2.0°C')
    && weatherUi.wt[4].includes('晴') && weatherUi.wt[4].includes('21.0°C')
    && weatherUi.wt[5].includes('mystery_kind')
    && tickTitle.includes('天氣：')],
  ['core animals in snapshot + wildlife tab tame buttons',
    Array.isArray(systemsUi.animals)
    && systemsUi.animals.length >= 20
    && ['rabbit','chicken','fox','deer','goat'].every(sp =>
      systemsUi.animals.some(a => a.species === sp))
    && systemsUi.wildHtml.includes('指定馴養')
    && !systemsUi.animalsHtml.includes('雞產蛋')
    && html.includes('drawAnimal') && html.includes('openSystems')],
  ['animal animation 30 frames + walk/eat/sleep selection + wolf hostile',
    systemsUi.animalFramesOk
    && ['walk1','walk2'].includes(systemsUi.walkFrame)
    && systemsUi.eatFrame==='eat' && systemsUi.sleepFrame==='sleep'
    && html.includes('ANIMALFRAMES') && html.includes('animalFrameName')],
  ['object animation tree sway/water flow/door/flames/smoke/station',
    html.includes('drawFlames') && html.includes('drawSmokePuffs')
    && html.includes('DOOR_OPEN') && html.includes('stationActive')
    && html.includes('windAmt') && html.includes('drawWaterFx')
    && typeof systemsUi.doorOpenAmt==='number'],
  ['mineral sparkle glints gold>coal, stone faint, all kinds draw',
    systemsUi.goldGlint>0.6 && systemsUi.coalGlint>0.1
    && systemsUi.coalGlint<systemsUi.goldGlint
    && systemsUi.stoneGlint>0.05 && systemsUi.stoneGlint<0.45
    && html.includes('drawMineralSparkle')
    && html.includes('mineralGlints')],
  ['tree species pine/cedar/bamboo/broadleaf/dead + big 2x2',
    systemsUi.treeSpeciesOk
    && ['pine','cedar','bamboo','broadleaf','dead'].every(sp=>
      systemsUi.snapSpecies.includes(sp))
    && systemsUi.snapBig>=8 && systemsUi.snapMembers>=24
    && html.includes('drawTree') && html.includes('treeSpecies')],
  ['trade caravan tab battery settlement UI',
    systemsUi.tradeHtml.includes('標準電池')
    && systemsUi.tradeHtml.includes('買價')
    && systemsUi.tradeHtml.includes('賣價')
    && systemsUi.tradeHtml.includes('藥品')
    && systemsUi.recipes.some(r =>
      r.id === 'make_standard_battery')
    && html.includes("sysCmd('/trade'")],
  ['faction demands tab accept/refuse UI',
    systemsUi.factionHtml.includes('自治派')
    && systemsUi.factionHtml.includes('醫療照護')
    && systemsUi.factionHtml.includes('接受')
    && systemsUi.factionHtml.includes('拒絕')
    && html.includes("sysCmd('/faction'")],
  ['medical/animals work groups + skill XP + health block',
    systemsUi.workGroups.includes('medical')
    && systemsUi.workGroups.includes('animals')
    && typeof systemsUi.skills.construction.xp_progress
      === 'number'
    && Array.isArray(systemsUi.health.conditions)
    && 'needs_bed_rest' in systemsUi.health
    && html.includes('需臥床休養') && html.includes('xp_progress')],
  ['rain/snow fx starts, draws, stops on clear',
    weatherUi.rainMode === 'rain' && weatherUi.rainParts > 0
    && weatherUi.snowMode === 'snow' && weatherUi.afterClear === null
    && html.includes('id="wxfx"') && html.includes('pointer-events:none')],
  ['wild hunt designate/cancel + meat/leather yield',
    batchUi.wildHunt.includes('已指定狩獵')
    && batchUi.wildHunt.includes('取消狩獵')
    && batchUi.wildHunt.includes('肉 12')
    && batchUi.wildHunt.includes('皮革 4')
    && html.includes("op:'designate_hunt'")
    && html.includes("op:'cancel_hunt'")],
  ['tamed slaughter designate/cancel + yield',
    batchUi.tamedSlaughter.includes('指定屠宰')
    && batchUi.tamedSlaughter.includes('取消屠宰')
    && batchUi.tamedSlaughter.includes('已指定屠宰')
    && batchUi.tamedSlaughter.includes('肉 8')
    && batchUi.tamedSlaughter.includes('皮革 3')
    && html.includes("op:'designate_slaughter'")
    && html.includes("op:'cancel_slaughter'")],
  ['remote trade without comms explains terminal/relay',
    batchUi.tradeNoComm.includes('商隊未到')
    && batchUi.tradeNoComm.includes('遠端訂購')
    && batchUi.tradeNoComm.includes('尚無通訊覆蓋')],
  ['remote trade catalogue order + pending order cancel/ETA',
    batchUi.tradeRemote.includes('遠端訂購')
    && batchUi.tradeRemote.includes('通訊終端')
    && batchUi.tradeRemote.includes('訂購1')
    && batchUi.tradeRemote.includes('訂購5')
    && batchUi.tradeRemote.includes('藥品')
    && batchUi.tradeRemote.includes('熟食')
    && batchUi.tradeRemote.includes('待送訂單')
    && batchUi.tradeRemote.includes('布料')
    && batchUi.tradeRemote.includes('費用 17')
    && batchUi.tradeRemote.includes('預計 第')
    && batchUi.tradeRemote.includes('取消訂單')
    && html.includes("sysCmd('/trade',{op:'order'")
    && html.includes("op:'cancel_order'")],
  ['leader appointed mode/votes/appoint buttons (factions only, T-WEB-29)',
    batchUi.factionLeader.includes('組長（指定）')
    && batchUi.factionLeader.includes('得票')
    && batchUi.factionLeader.includes('指定組長')
    && batchUi.factionLeader.includes('恢復推選')
    && batchUi.factionLeader.includes('立即推選')
    && batchUi.factionLeader.includes('工作加成')
    && !batchUi.missionLeader.includes('組長（指定）')
    && html.includes("sysCmd('/leader',{op:'appoint'")
    && html.includes("op:'clear_appointment'")
    && html.includes("op:'elect'")],
  ['leader absent falls back to leader_id elected (defensive)',
    batchUi.factionNoLeader.includes('組長（推選）')
    && batchUi.factionNoLeader.includes('指定組長')],
  ['growing zone soil moisture + irrigation status',
    batchUi.zoneMoisture.includes('土壤濕度：65%')
    && batchUi.zoneMoisture.includes('作物 60%')
    && batchUi.zoneMoisture.includes('已灌溉')],
  ['new item/action i18n',
    batchUi.i18n.meal === '熟食' && batchUi.i18n.cheese === '起司'
    && batchUi.i18n.meat === '肉' && batchUi.i18n.leather === '皮革'
    && batchUi.i18n.cloth === '布料' && batchUi.i18n.clothing === '衣物'
    && batchUi.i18n.hunt === '狩獵' && batchUi.i18n.slaughter === '屠宰'
    && batchUi.i18n.rescue === '救援' && batchUi.i18n.irrigate === '灌溉'],
  ['inspector tabs 狀態/裝備/技能/AI + panels',
    ['status','gear','skills','ai'].every(t =>
      html.includes(`data-insptab="${t}"`) || html.includes("data-insptab=\"${t}\"")
      || html.includes(`tabBtn('${t}'`))
    && html.includes('insptabs') && html.includes('data-insppanel')
    && html.includes('function inspTab')],
  ['inspector status panel excludes gear, gear panel includes it', (() => {
    const st = html.slice(html.indexOf("panel('status'"), html.indexOf("panel('ai'"));
    const gr = html.slice(html.indexOf("panel('gear'"));
    return st.length > 0 && gr.length > 0
      && !st.includes('衣物：') && !st.includes('武器：') && !st.includes('義肢／植入：')
      && gr.includes('衣物：') && gr.includes('武器：') && gr.includes('義肢／植入：')
      && !gr.includes('作息／指派'); // T-WEB-29: assign panel owns it
  })()],
  ['iPad layout: viewport meta + dvh + safe-area',
    html.includes('name="viewport"') && html.includes('100dvh')
    && html.includes('safe-area-inset-bottom')],
  ['inspector clothing + needs_rescue rescue button',
    htmlPath.includes('pages')
      ? html.includes("sysCmd('/rescue',{pawn_id:")
        && html.includes('needs_rescue') && html.includes('p.clothing')
        && html.includes('需救援')
      : inspectorHtml.includes('衣物：衣物')
        && inspectorHtml.includes('需救援')
        && inspectorHtml.includes('救援</button>')
        && inspectorHtml.includes("sysCmd('/rescue',{pawn_id:")],
  ['new recipes zh/en labels in production select',
    batch2Ui.recipeHtml.includes('煮馬鈴薯餐')
    && batch2Ui.recipeHtml.includes('煮米飯餐')
    && batch2Ui.recipeHtml.includes('製作義肢手臂')
    && batch2Ui.recipeHtml.includes('製作義肢腿')
    && batch2Ui.recipeHtml.includes('製作神經植入體')
    && batch2Ui.i18n2.arm === '義肢手臂'
    && batch2Ui.i18n2.leg === '義肢腿'
    && batch2Ui.i18n2.implant === '神經植入體'
    && batch2Ui.i18n2.armEn.includes('Prosthetic arm')],
  ['sprinkler production blueprint + card powered/radius/fault',
    batch2Ui.archProd.includes('灑水器')
    && batch2Ui.archProd.includes('零件×2')
    && batch2Ui.sprinklerInfo.includes('灑水器')
    && batch2Ui.sprinklerInfo.includes('灑水運作中')
    && batch2Ui.sprinklerInfo.includes('供電中')
    && batch2Ui.sprinklerInfo.includes('灌溉半徑：3 格')
    && batch2Ui.sprinklerInfo.includes('故障風險')
    && batch2Ui.sprinklerActs.includes('維修')
    && html.includes('drawSprinkler')
    && html.includes('sprinkler_radius')
    && html.includes('sprinkler_active')
    && html.includes("sprinkler:'灑水器'")],
  ['inspector prosthetics + leader assignment + away',
    htmlPath.includes('pages')
      ? html.includes('p.prosthetics') && html.includes('p.away')
        && html.includes('leader_assignment')
        && html.includes('義肢／植入') && html.includes('遠征中')
      : inspectorHtml.includes('義肢／植入：義肢腿')
        && !inspectorHtml.includes('組長分工') // factions panel owns assignments
        && !inspectorActs.includes('安裝義肢手臂') // gear-tab only (T-WEB-28)
        && pawnbar2.includes('遠征中')],
  ['expedition panel maps/members/list render',
    batch2Ui.expMaps.includes('本營地')
    && batch2Ui.expMaps.includes('北境廢墟')
    && !batch2Ui.expMaps.includes('種子 12345')
    && (batch2Ui.expMaps.includes('選為目的地')
      || batch2Ui.expMaps.includes('已選'))
    && batch2Ui.expMaps.includes('單程約 0.5 天')
    && batch2Ui.expMaps.includes('危險')
    && html.includes('id="worldmap"')
    && !html.includes('id="expdest"')
    && !html.includes('id="expseed"')
    && batch2Ui.expMembers.includes('閒置')
    && batch2Ui.expMembers.includes('遠征中')
    && batch2Ui.expList.includes('北境廢墟遠征')
    && batch2Ui.expList.includes('探索中')
    && batch2Ui.expList.includes('進度 40%')
    && batch2Ui.expList.includes('發現零件堆')
    && batch2Ui.expList.includes('召回')
    && html.includes('expeditionwin') && html.includes('openExpeditions')
    && html.includes('data-menu="expedition"')],
  ['T-CORE-37 settlements list hostile/allied + intent buttons',
    batch2Ui.expSettlements.includes('鐵爪營地')
    && batch2Ui.expSettlements.includes('敵對')
    && batch2Ui.expSettlements.includes('麥田公社')
    && batch2Ui.expSettlements.includes('友好')
    && batch2Ui.expSettlements.includes("pickSettlement(0,'raid')")
    && batch2Ui.expSettlements.includes("pickSettlement(1,'trade')")
    && batch2Ui.expSettlements.includes("pickSettlement(1,'diplomacy')")
    && html.includes('payload.settlement_id')
    && html.includes('payload.intent')],
  ['expedition launch/recall payloads',
    JSON.stringify(batch2Ui.sent[0]) === JSON.stringify(
      ['/expedition',{op:'launch',member_ids:[batch2Ui.p0id],
       site_id:8,food:6,clean_water:4}])
    && JSON.stringify(batch2Ui.sent[1]) === JSON.stringify(
      ['/expedition',{op:'recall',id:7}])
    && batch2Ui.expMsgAfter.includes('遠征已出發')],
  ['incidents refugee/ambush/equipment labels + buttons',
    batch2Ui.incidentLabels.includes('難民求助')
    && batch2Ui.incidentLabels.includes('商隊遇襲')
    && batch2Ui.incidentLabels.includes('設備故障')
    && (htmlPath.includes('pages')
      ? html.includes("incidentCmd('accept_refugee'")
        && html.includes("incidentCmd('refuse_refugee'")
        && html.includes('caravan_ambush')
        && html.includes('equipment_failure')
      : evHtml2.includes('難民求助') && evHtml2.includes('阿禾')
        && evHtml2.includes('接受難民') && evHtml2.includes('拒絕')
        && evHtml2.includes('商隊遇襲')
        && evHtml2.includes('設備故障')
        && evHtml2.includes('水缸破損漏水')
        && evHtml2.includes('focusCamera(51,50)'))],
  ['incident accept/refuse payloads',
    JSON.stringify(batch2Ui.sent[2]) === JSON.stringify(
      ['/incident',{op:'accept_refugee',id:3}])
    && JSON.stringify(batch2Ui.sent[3]) === JSON.stringify(
      ['/incident',{op:'refuse_refugee',id:3}])],
  ['leader assignments table in factions panel',
    batch2Ui.leaderAssignHtml.includes('目前分工表')
    && batch2Ui.leaderAssignHtml.includes('最近分工 第1天')
    && batch2Ui.leaderAssignHtml.includes('食物短缺')
    && batch2Ui.leaderAssignHtml.includes('到期 第1天')
    && html.includes('last_assignment_tick')],
  ['install prosthetic button + payload',
    batch2Ui.installActs.includes('安裝義肢手臂')
    && batch2Ui.installActs.includes('Prosthetic arm')
    && batch2Ui.installActs.includes('安裝神經植入體')
    && !batch2Ui.installActs.includes('安裝義肢腿')
    && JSON.stringify(batch2Ui.sent[4]) === JSON.stringify(
      ['/pawn',{op:'install_prosthetic',pawn_id:batch2Ui.p0id,
       item:'prosthetic_arm'}])],
  ['pages routes expedition/incident/pawn',
    !htmlPath.includes('pages')
    || (html.includes("'/expedition':'expedition'")
      && html.includes("'/incident':'incident'")
      && html.includes("'/pawn':'pawn'"))],
  ['pages sysCmd routes animal/trade/leader/rescue',
    !htmlPath.includes('pages')
    || (html.includes("'/animal':'animal'")
      && html.includes("'/trade':'trade'")
      && html.includes("'/leader':'leader'")
      && html.includes("'/rescue':'rescue'"))],
  ['hostiles draw raider/wolf + pick + alert links (no top chip, T-WEB-29)',
    batch3Ui.labels.join(' ').includes('襲擊者')
    && batch3Ui.labels.join(' ').includes('狼')
    && batch3Ui.pickedId === 11
    && batch3Ui.alerts.length === 2
    && batch3Ui.alerts[0].includes('警報：襲擊者')
    && batch3Ui.alerts[0].includes('HP 30/50')
    && batch3Ui.alerts[0].includes('focusCamera(52,48)')
    && !batch3Ui.survHostile.includes('⚔️ 敵對') // T-WEB-29 tracker owns hostile alert
    && html.includes('drawHostile') && html.includes('hostilesNow')
    && html.includes('pickHostile(fx,fy)')],
  ['weapon acts equip buttons (stock only) + drafted hint',
    !batch3Ui.combatActs.includes('武器：') // T-WEB-29 gear panel owns weapon line
    && !batch3Ui.combatActs.includes('(rifle)')
    && batch3Ui.combatActs.includes('裝備 短刀') && batch3Ui.combatActs.includes('庫存 1') && !batch3Ui.combatActs.includes('(knife)')
    && !batch3Ui.combatActs.includes('裝備步槍')
    && batch3Ui.combatActs.includes('徵召中')
    && batch3Ui.combatActs.includes('右鍵點敵對')
    && batch3Ui.gearWeapon === '弓'
    && html.includes('weaponActsHtml') && html.includes('isDrafted')
    && html.includes('pawnWeapon')],
  ['hostile info card + attack button',
    batch3Ui.hostileInfo.includes('襲擊者')
    && batch3Ui.hostileInfo.includes('HP 30／50')
    && batch3Ui.hostileActs.includes('attackHostile(11)')
    && batch3Ui.hostileActs.includes('攻擊（')],
  ['combat equip/attack payloads',
    JSON.stringify(batch3Ui.sent[0]) === JSON.stringify(
      ['/combat',{op:'equip',pawn_id:batch3Ui.p0id,weapon:'knife'}])
    && JSON.stringify(batch3Ui.sent[1]) === JSON.stringify(
      ['/combat',{op:'attack',pawn_id:batch3Ui.p0id,hostile_id:11}])],
  ['refugee preview background/top skills/traits',
    batch3Ui.preview.includes('阿禾')
    && batch3Ui.preview.includes('背景：流浪醫師')
    && batch3Ui.preview.includes('最高技能：建造 12、醫療 9、烹飪 4')
    && batch3Ui.preview.includes('特質：樂觀、夜貓子')
    && batch3Ui.previewList.includes('背景：農夫')
    && batch3Ui.previewList.includes('農耕 7')
    && batch3Ui.previewEmpty === ''
    && html.includes('previewHtml(i)')],
  ['expedition minimap canvas + terrain/resources/party draw',
    batch3Ui.expList3.includes('expminimap')
    && batch3Ui.expList3.includes('data-exp="7"')
    && batch3Ui.expList3.includes('目的地小地圖')
    && !batch3Ui.expList3.includes('隊伍位置 (2,2)')
    && batch3Ui.expList3.includes('鐵礦石')
    && batch3Ui.expList3.includes('金礦石×2')
    && batch3Ui.drawn.cells === 12
    && batch3Ui.drawn.resources === 2
    && batch3Ui.drawn.party === true
    && batch3Ui.counts.fillRect >= 13 && batch3Ui.counts.arc >= 4
    && batch3Ui.drawnNull === null
    && html.includes('drawExpPreview')
    && html.includes('position:static;width:180px')],
  ['world seed/share code display + copy + import payload',
    batch3Ui.seedHtml[0] === '987654321'
    && batch3Ui.seedHtml[1] === 'NUWA-987654321-ABCD'
    && batch3Ui.seedHtml[2] === 'NUWA-987654321-ABCD'
    && batch3Ui.copied === true
    && batch3Ui.copiedText === 'NUWA-987654321-ABCD'
    && JSON.stringify(batch3Ui.sent[2]) === JSON.stringify(
      ['/seed',{op:'import',code:'NUWA-111-XYZ'}])
    && html.includes('seedwin') && html.includes('copySeed')
    && html.includes("['seed','種子','seedwin'")],
  ['tutorial panel highlight/done + skip/reset payloads',
    batch3Ui.tutHtml.includes('採集食物')
    && batch3Ui.tutHtml.includes('補淨水')
    && batch3Ui.tutHtml.includes('○ 蓋房子')
    && batch3Ui.tutHtml.includes('border:2px solid var(--vermillion)')
    && batch3Ui.tutDisplay === 'block'
    && JSON.stringify(batch3Ui.sent[3]) === JSON.stringify(
      ['/tutorial',{op:'skip'}])
    && JSON.stringify(batch3Ui.sent[4]) === JSON.stringify(
      ['/tutorial',{op:'reset'}])
    && html.includes('tutorialwin') && html.includes('跳過教學')
    && html.includes('重置教學')
    && html.includes("['tutorial','教學'")],
  ['combat/seed/tutorial graceful when fields absent',
    batch3Ui.graceful.alerts === 0
    && batch3Ui.graceful.seed.includes('尚未提供 world_seed')
    && batch3Ui.graceful.tut.includes('尚未提供教學步驟')
    && batch3Ui.graceful.weapon === '無（徒手）'
    && batch3Ui.graceful.preview === ''
    && batch3Ui.graceful.map.includes('尚未提供 map_preview')],
  ['index loop weapon/drafted + hostile alert + preview card',
    htmlPath.includes('pages')
      ? html.includes('weaponLabel(pawnWeapon(p))')
        && html.includes('hostileAlertsHtml()')
        && html.includes('maybeAutoTutorial')
      : combatLoopHtml.includes('武器：步槍') && !combatLoopHtml.includes('(rifle)')
        && combatLoopHtml.includes('徵召中：右鍵點敵對')
        && combatEvHtml.includes('警報：襲擊者')
        && combatEvHtml.includes('背景：流浪醫師')
        && combatEvHtml.indexOf('背景：流浪醫師')
           < combatEvHtml.indexOf('接受難民')
        && !combatSurvHtml.includes('⚔️ 敵對')
        && !combatSurvHtml.includes('種子')],
  ['wires draw + power networks topbar/outage summary',
    batch4Ui.wireDrawn === 4
    && batch4Ui.survPower.includes('停電')
    && batch4Ui.survPower.includes('電網 2 個')
    && batch4Ui.survPower.includes('電線 4 格')
    && batch4Ui.powerText.includes('電網 2 個')
    && batch4Ui.powerText.includes('停電電網 #2')
    && html.includes('drawWires()')
    && html.includes('snap.wires')],
  ['object card network_id + powered state, wire cell card',
    batch4Ui.lampInfo.includes('電網：#2')
    && batch4Ui.lampInfo.includes('未供電')
    && batch4Ui.lampInfo.includes('停電')
    && batch4Ui.wireCellInfo.includes('電線：電網 #2')
    && html.includes('objectNetworkHtml')],
  ['wire blueprint auto in power category with label/cost + i18n',
    batch4Ui.archPower.includes('電線')
    && batch4Ui.archPower.includes('鋼材×1')
    && batch4Ui.i18n.wire === '電線'
    && batch4Ui.i18n.arrow === '箭矢'
    && html.includes("wire:'電線'") && html.includes("arrow:'箭矢'")],
  ['bow inspector ammo/quiver/cover + reload button/payload',
    batch4Ui.weaponText.includes('箭矢 3')
    && batch4Ui.weaponText.includes('箭袋 12')
    && batch4Ui.weaponText.includes('掩體 40%')
    && batch4Ui.bowActs.includes('補箭')
    && batch4Ui.bowActs.includes('reloadWeapon(' + batch4Ui.p0id + ')')
    && JSON.stringify(batch4Ui.sent4[0]) === JSON.stringify(
      ['/combat',{op:'reload',pawn_id:batch4Ui.p0id}])
    && html.includes("op:'reload'")],
  ['hostile card cover %',
    batch4Ui.hostileCoverInfo.includes('掩體 25%')
    && html.includes('coverPct(h.cover)')],
  ['expedition party members/actions/nodes/loot/log/phase',
    batch4Ui.expList4.includes('採集中')
    && batch4Ui.expList4.includes(batch4Ui.p1name)
    && batch4Ui.expList4.includes('採集')
    && batch4Ui.expList4.includes(batch4Ui.p0name)
    && batch4Ui.expList4.includes('搬運')
    && batch4Ui.expList4.includes('鐵礦石')
    && batch4Ui.expList4.includes('剩 4')
    && batch4Ui.expList4.includes('戰利品')
    && batch4Ui.expList4.includes('鐵礦石×3')
    && batch4Ui.expList4.includes('最近紀錄')
    && batch4Ui.expList4.includes('採到鐵礦石')
    && batch4Ui.drawn4.members === 2
    && batch4Ui.drawn4.nodes === 2
    && batch4Ui.drawn4.party === true
    && batch4Ui.counts4.arc >= 4
    && html.includes('expDetailHtml(e)')
    && html.includes('party_members')],
  ['wires/ammo/cover/expedition graceful when fields absent',
    batch4Ui.graceful4.wires === 0
    && batch4Ui.graceful4.power === ''
    && batch4Ui.graceful4.weapon === ''
    && batch4Ui.graceful4.obj === ''
    && batch4Ui.graceful4.members === 0
    && batch4Ui.graceful4.nodes === 0
    && batch4Ui.graceful4.exp.includes('戰利品')
    && batch4Ui.graceful4.surv.includes('人口')
    && !batch4Ui.graceful4.acts.includes('武器：')],
  ['touch 1-finger drag pans, no tap mis-select',
    touchTest.panCamX === 47 && touchTest.panFollow === null
    && touchTest.panNoSelect],
  ['touch tap within 10px selects pawn', touchTest.tapSelects],
  ['touch pinch zooms anchored + clamps, lift-to-pan no jump',
    touchTest.pinchT === 40 && touchTest.pinchCam[0] === 50
    && touchTest.pinchCam[1] === 50 && touchTest.pinchClamp === 48
    && Math.abs(touchTest.liftPanDelta + 20 / 48) < 1e-9
    && touchTest.pinchNoSelect],
  ['touch long-press opens context menu, release no select',
    touchTest.longTimer && touchTest.longMenu && touchTest.longNoSelect],
  ['touch designate drag emulates mouse, camera still',
    touchTest.desigStart && touchTest.desigCam === 50
    && touchTest.desigDone],
  ['T-WEB-26/30/32 touch deploy exact cell, drag preview only, tap deploys + rotate btn',
    touchTest.bpDeploy && touchTest.bpDoubleTapOnce && touchTest.prefabDeploy && touchTest.moveDeploy
    && touchTest.desigOnce && touchTest.rotateBtn
    && touchTest.bpTapCell && touchTest.bpReleaseCell && touchTest.bpScaledCell
    && touchTest.bpDragPreview && touchTest.bpDragNoDeploy && touchTest.bpTapAfterDrag
    && html.includes('id="rotatebtn"') && html.includes('rotatePrefab()')
    && html.includes("synthMouse('click',rel)")
    && html.includes('changedTouches') && html.includes('function eventPos')
    && !html.includes('.offsetX')
    && html.includes('if(bpMode||moveMode){closePanels();return;}')],
  ['T-WEB-59/60 tracker humanized + unified placement preview-confirm',
    touchTest.bpTapPositionsOnly
    && html.includes('wolves:') && html.includes('Math.round(h.hp)')
    && !html.includes('警報：${esc(hostileLabel(h))} (${h.x}')
    && !html.includes('fillText(BP_ICON[c.structure]')
    && html.includes('isPlacementMode()){const c=clampCell(x,y);x=c.x;y=c.y;hoverCell={x,y};showPlaceConfirm({x,y});return;}')],
  ['T-WEB-45 drag confirm ✓ deploys preview cell, ✕ cancels, tap kept',
    touchTest.bpConfirmShown && touchTest.bpConfirmCancel
    && touchTest.bpConfirmHoverMoved && touchTest.bpConfirmDeployPreviewCell
    && touchTest.bpTapAfterDrag
    && html.includes('id="placeconfirm"') && html.includes('id="placeok"')
    && html.includes('confirmPlace()') && html.includes('cancelPlaceConfirm()')
    && html.includes('showPlaceConfirm(hoverCell')],
  ['T-WEB-61 placement trigger points (panel/minimap/release/offset)',
    touchTest.bp61PanelClosed && touchTest.bp61MinimapPositions
    && touchTest.bp61MouseRelease && touchTest.bp61StartMove
    && touchTest.bp61ConfirmOffset
    && html.includes('id="placehint"')
    && html.includes('pointer-events:none;background:var(--charcoal)')
    && html.includes('#events.placing a')
    && html.includes('function placeMouseUp')
    && html.includes('function startMove')
    && html.includes('closePanels();follow=null;')],
  ['T-WEB-62 preview locked on confirm (no jump to button)',
    touchTest.bp62HoverLocked && touchTest.bp62ConfirmNoReposition
    && touchTest.bp62DeployLocked
    && html.includes('function previewCell()')
    && html.includes("closest('#placeconfirm')")],
  ['touch wiring present in both clients',
    html.includes("addEventListener('touchstart'")
    && html.includes("addEventListener('touchmove'")
    && html.includes('touch-action:none')],
  ['pages routes combat/seed/tutorial/new_game',
    !htmlPath.includes('pages')
    || (html.includes("'/combat':'combat'")
      && html.includes("'/seed':'seed'")
      && html.includes("'/tutorial':'tutorial'")
      && html.includes("'/new_game':'new_game'"))],
  ['char select: 8 cards, preselect 3, confirm gated at 2/4',
    charSelTest.pool === 8 && charSelTest.cards === 8
    && charSelTest.cardName
    && charSelTest.preselected.length === 3
    && charSelTest.confirmEnabled
    && charSelTest.disabledAt2 && charSelTest.disabledAt4
    && charSelTest.hint2.includes('已選 2/3')],
  ['char select: random 3 + confirm posts pool-ordered new_game',
    charSelTest.randomOk && charSelTest.closed
    && charSelTest.sent.length === 1
    && charSelTest.sent[0][0] === '/new_game'
    && typeof charSelTest.sent[0][1].seed === 'number'
    && JSON.stringify(charSelTest.sent[0][1].characters)
      === JSON.stringify([snap.character_pool[2].id,
        snap.character_pool[4].id, snap.character_pool[6].id])
    && charSelTest.sent[0][1].map_size === 250
    && charSelTest.sent[0][1].map_type === 'plains'],
  ['first-month: map select/ruins/tent/scavenge/prisoner wiring',
    html.includes('id="mapsizes"') && html.includes('id="maptypes"')
    && html.includes('map_size:mapSizeSel')
    && html.includes('map_type:mapTypeSel')
    && html.includes("data-order=\"scavenge\"")
    && html.includes('drawFirstMonthObj')
    && html.includes('snap.ruins')
    && html.includes('prisonerCmd')
    && (snap.w === 250)
    && Array.isArray(snap.ruins) && snap.ruins.length > 0],
  ['pawn sprite follows char_index, legacy id fallback',
    charSelTest.spriteCharIndex && charSelTest.spriteLegacyFallback
    && html.includes('p.char_index!=null?p.char_index:p.id')],
  ['T-WEB-67 RW zones full set + box-select + shrink + settings',
    html.includes('zone:dumping') && html.includes('area:home')
    && html.includes('area:build_roof')
    && html.includes('area:remove_roof')
    && html.includes('area:clear_snow')
    && html.includes('縮小區域') && html.includes('允許區')
    && html.includes('function zoneCellOk')
    && html.includes('function postBoxDrag')
    && html.includes('部署 ')
    && html.includes('setStockpilePrio')
    && html.includes('toggleStockpileCat')
    && html.includes('儲存優先級')
    && html.includes("field==='zones'")],
  ['T-WEB-68 wall flush exterior + no coords + fmtPrice + bp no char',
    html.includes('function floorAt') && html.includes('const vx=ix>0?0')
    && !html.includes('座標 ${')
    && html.includes('function fmtPrice')
    && html.includes('fmtPrice(c.prices[k].buy)')
    && html.includes('fmtPrice(pr.buy)') && html.includes('fmtPrice(pr.sell)')
    && !html.includes('fillText(st[1]')
    && !html.includes('fillText(BP_ICON[c.structure]')],
  ['T-WEB-69 floor/door/outdoor paving junctions auto-complete',
    html.includes('function paveJunction') && html.includes('function drawThreshold')
    && html.includes('function terrainAt') && html.includes('window._wallDoorSet')
    && html.includes('diagonal touch: filler wedge')
    && html.includes('different paving: blend')
    && html.includes('apron: paving continues through the opening')
    && html.includes('union of side rects')
    && html.includes('auto-door junction under sprite')
    && html.includes('planks: global rows')],
  ['T-WEB-70 sleeping bag in-bag pose vs bed blanket pose separate',
    html.includes('sleeping bag and bed are separate sleep poses')
    && html.includes('head + shoulders only')
    && html.includes('quilted bag shell')
    && html.includes('blanket sheet over lower body (T-WEB-57), bed only')],
  ['T-WEB-71 selected animal popup follows, selection by id',
    html.includes('selected animal runs away')
    && html.includes('selection tracks the animal')
    && html.includes('selected animal ring follows')
    && html.includes("selObj.type==='animal'||selObj.type==='caravan'")],
  ['T-WEB-72 bills page RW cards + popup no coords/fault/fertility filler',
    html.includes('billcard') && html.includes('reciperow')
    && html.includes('prodfilters') && html.includes("op:'set'")
    && html.includes('指定庫存') && html.includes('billprog')
    && !html.includes('id="billrecipe"')
    && !html.includes('座標') && !html.includes('故障風險：')
    && !html.includes('肥力：0.00') && html.includes('#objacts{display:grid')], // T-WEB-106 acts grid
  ['T-WEB-73 close buttons render-drawn CSS X, no text glyph, no empty box',
    html.includes('.panelx::before,.panelx::after,#objpopupx::before,#objpopupx::after,#stocktoggle::before,#stocktoggle::after')
    && html.includes('transform:translate(-50%,-50%) rotate(45deg)')
    && html.includes('transform:translate(-50%,-50%) rotate(-45deg)')
    && html.includes('id="stocktoggle" onclick="closeTopbar()" title="關閉" aria-label="關閉"></button>')
    && html.includes('class="panelx" onclick="document.getElementById(\'prodwin\').style.display=\'none\'" title="關閉" aria-label="關閉"></button>')
    && html.includes("x.setAttribute('aria-label','關閉')")
    && !html.includes('aria-label="關閉">✕</button>')],
  ['T-WEB-74 bills stock dedup + iPad density',
    html.includes('(數字)=庫存') && !html.includes('庫存 ${have}')
    && html.includes('width:min(680px,calc(100vw - 24px))')
    && html.includes('目標庫存 ${b.amount}')],
  ['T-WEB-75 missing material distinct red whole segment incl stock',
    html.includes('.billio .miss,.reciperow .rio .miss{color:#B42318;background:#FBE3DC')
    && html.includes('missing material whole segment red incl stock')
    && html.includes('紅色=缺料')
    && html.includes('style="color:#B42318;font-weight:700"')],
  ['T-WEB-76 bill drag handle vertical at card front, no up/down buttons',
    html.includes('class="billdrag" title="拖曳調整優先級"')
    && html.includes('.billdrag{flex:0 0 18px;align-self:stretch')
    && html.includes('touch-action:none')
    && html.includes('onpointerdown="billDragStart(event,')
    && html.includes("post('/bill',{op:'move',id:d.id,to:g})")
    && html.includes('data-bill-i="${localIdx[b.id]}"')
    && !html.includes("billOp('up'") && !html.includes("billOp('down'")],
  ['T-WEB-77 stock overview in filter area, no made-count',
    html.includes('stockoverview') && html.includes('stockOverviewHtml(recipes,stock)')
    && html.includes('class="stockchip${n<=0?\' zero\':\'\'}"')
    && !html.includes('已做')],
  ['T-WEB-78 drag bar integrated into frame, bill card two lines',
    html.includes('drag bar integrated into card frame + two-line card')
    && html.includes('.billcard{position:relative;display:flex;gap:0')
    && html.includes('border-right:1.5px solid var(--wood);border-radius:0')
    && html.includes('grid-template-rows:24px 30px')
    && html.includes('<span class="billio">${billIoHtml(r)}</span></div>')
    && html.includes('.billprog{position:absolute;left:18px;right:0;bottom:0;height:3px')
    && !html.includes('<div class="billio">')],
  ['T-WEB-79 stock chips capped width: wrap+scroll box, abbrev',
    html.includes('max-height:58px;overflow-y:auto;overflow-x:hidden')
    && html.includes('.stockoverview.expanded{max-height:118px}')
    && html.includes('max-width:100%;overflow:hidden;text-overflow:ellipsis')
    && html.includes('function fmtStockNum(n)')
    && html.includes("return Math.floor(n/10000)+'萬'")],
  ['T-WEB-80 stock overview whole collapsed by default, click expands',
    html.includes('let stockOverviewExpanded=false; // T-WEB-80 whole overview collapsed by default')
    && html.includes('class="stockoverview collapsed"')
    && html.includes('if(!stockOverviewExpanded) // T-WEB-80 default: whole thing folded, header only')
    && html.includes("stockOverviewExpanded?'▾ 收合':'▸ 展開'")
    && html.includes('庫存 ${all.length} 項')
    && html.includes('缺 ${zeroN}')
    && !html.includes('const CAP=16')],
  ['T-WEB-81 bill mode forever leftmost, stepper restored visible',
    html.includes("[['forever','無限'],['count','做 N 個'],['until','指定庫存']]")
    && html.includes('class="billstep"')
    && html.includes('.billstep{display:inline-flex;align-items:center;gap:2px;flex:0 0 auto}')
    && (html.match(/class="billstep"/g)||[]).length>=2],
  ['T-WEB-82 bills screenshot: panel capped, filters sticky, recipe no wrap, touch hover, forever optimistic',
    html.includes('#prodwin{width:min(680px,calc(100vw - 24px));max-height:calc(100dvh - 112px)')
    && html.includes('#prodfilters{position:sticky;top:39px')
    && html.includes('.reciperow .rio{font-size:12.5px;line-height:1.6;white-space:nowrap;overflow:hidden;text-overflow:ellipsis')
    && html.includes('class="rhead"')
    && html.includes('@media (hover:none){#prodwin button:hover')
    && html.includes('.billctl input[type=text]{width:44px;height:30px;min-height:30px')
    && html.includes('T-WEB-82 optimistic: selection shows at once')
    && html.includes("if(b){b.mode=mode;b.amount=amount;")],
  ['T-WEB-83 social log includes listener target',
    html.includes('e.pawn_id===p.id||e.listener_id===p.id||(e.participant_ids||[]).includes(p.id)')
    && html.includes("e.listener_id!=null?' → '+esc(pawnNameById(e.listener_id))")
    && html.includes("e.topic==='topic.player_dialogue'?' → 指揮官'")],
  ['T-WEB-84 bill mode onclick is a call not arrow definition (forever tap flash-red fix)',
    html.includes("expr.replace('MODE',\"'\"+m+\"'\")")
    && html.includes('billSet(${b.id},MODE,${b.amount})')
    && !html.includes('m=>billSet')
    && !html.includes('m=>{billDraftOf')],
  ['T-WEB-85 inspector skills+status side-by-side 2-col grid',
    html.includes('.inspgrid{display:grid;grid-template-columns:1fr 1fr;gap:4px 8px')
    && html.includes('<div class="inspgrid">${skills}</div>')
    && html.includes('`<div class="inspgrid">`+bar(')
    && (html.match(/class="inspcell"/g)||[]).length>=2
    && !html.includes('min-width:104px')
    && html.includes("'★'.repeat(v.passion)")],
  ['T-WEB-86 per-bench production queue (RW): click bench opens its queue',
    html.includes('function openProdBench(x,y,kind)')
    && html.includes('openProdBench(selObj.x,selObj.y,selObj.kind)')
    && html.includes('openProdBench(o.x,o.y,o.kind)')
    && html.includes('function benchList()')
    && html.includes("b.x===prodBench.x&&b.y===prodBench.y")
    && html.includes('...(bench?{x:bench.x,y:bench.y}:{})')
    && html.includes("op:'clear',x:prodBench.x,y:prodBench.y")
    && html.includes('先選工作台')
    && html.includes('每台 1 人依序執行')],
  ['T-WEB-87 drag reorder really changes (ord sort + optimistic)',
    html.includes('sort((a,b)=>(a.ord||0)-(b.ord||0))')
    && html.includes('optimistic local reorder within bench group')
    && html.includes("post('/bill',{op:'move',id:d.id,to:g})")],
  ['T-WEB-88 all menus basic-principle review: render/no-native, concise, shortage-red, drag, no coords',
    !html.includes('type="checkbox"') && !html.includes('type="number"')
    && !/[^.]\bconfirm\('/.test(html) && !/[^.]\balert\('/.test(html)
    && html.includes('function uiConfirm(msg,fn)') && html.includes('function uiToast(msg)')
    && html.includes('function menuDragStart(ev,id)') && html.includes('class="grip"')
    && html.includes("if(short)b.classList.add('miss')")
    && html.includes('缺前置：') && html.includes('canBuy') && html.includes('afford(1)')
    && html.includes('function expSupply(id,d)') && html.includes('function dbgToggle(b)')
    && html.includes('function aiToggleEnabled()')
    && !html.includes("showCtx(objTitle(o)+' ('")
    && !html.includes('allowed_area.x1')
    && !html.includes('>Architect<') && !html.includes('world_seed：')
    && html.includes("'★'.repeat(sk.passion||0)")
    && html.includes('紅框＝目前時刻') && !html.includes('黃框＝目前時刻')],
  ['T-CORE-20 wire drag-line through walls + visible over wall',
    html.includes('function wireLineCells(a)')
    && html.includes('function postWireLine(a)')
    && html.includes("bpMode==='wire' // T-CORE-20")
    && html.includes('電線：拖曳拉線部署，可直接穿過牆')
    && html.includes('T-CORE-20 wire through wall stays visible')],
  ['T-CORE-21 wire copper/iron/scrap alternatives',
    html.includes('T-CORE-21 wire metal alternatives')
    && html.includes("copper_ore:'銅礦石'")
    && html.includes("wire_metal:'銅/鐵/廢金屬'")
    && html.includes('銅/鐵/廢金屬×')
    && html.includes('stockFor(k)<v')
    && html.includes('deliveredFor(bp,k)')],
  ['T-CORE-23 mountain rock hosts minerals',
    (snap.terrain || []).includes(8)
    && html.includes('rock interior texture over dual-grid body')
    && html.includes("8:{name:'山岩'")
    && html.includes('tc===8')
    && (snap.resources || []).filter(r =>
        ['stone','iron','copper','gold','coal'].includes(r.kind))
        .every(r => snap.terrain[Math.floor(r.y) * snap.w
            + Math.floor(r.x)] === 8)],
  ['T-ART-08 water fx over dual-grid (T-WEB-111)',
    html.includes('function drawWaterFx()')
    && html.includes('drawDualGridTerrain();')],
  ['T-WEB-89 screenshot snow/cabin2/alert/blueprint',
    html.includes('T-WEB-89 snow seamless')
    && !html.includes("ellipse(px+T*(0.3+hsh*0.4),py+T*0.72")
    && html.includes('prefabZh(id)')
    && html.includes('g.stock>0') // T-WEB-91 stock/demand display supersedes demand!==missing
    && html.includes('background:rgba(46,41,36,0.72)')
    && html.includes('T-WEB-89 contiguous prefab')
    && html.includes('no black stripe on untouched')],
  ['T-CORE-24 rich prefab catalogue + simple unpowered cabin',
    (htmlPath.includes('pages') // pages WASM rebuilt by CI from source
      || (extraUi.prefabs.split(',').length === 12
        && extraUi.prefabs.includes('cabin_simple')
        && extraUi.prefabs.includes('defense_post')))
    && html.includes('T-CORE-24 rich prefab catalogue')
    && html.includes("cabin_simple:'簡化小屋（無電・2人）'")
    && html.includes('for(const d of (snap.prefabs||[]))')
    && !html.includes("mkBtn(r,'工作間")],
  ['T-WEB-90 screenshot rock/snow/alert/designation',
    html.includes('rock interior texture over dual-grid body')
    && !html.includes("ctx.lineTo(px+T*(0.35+hsh*0.3),py+T*0.55)")
    && html.includes('T-WEB-90 overdraw')
    && html.includes('T-WEB-90 tracker uniform column')
    && html.includes('function recipeShort')
    && html.includes('T-WEB-90 dedupe + corner badge')
    && html.includes('T-WEB-90 minimap speckle down')
    && html.includes('T-WEB-90 above bottombar')
    && html.includes('T-WEB-95 snow on canopy')],
  ['T-WEB-91 screenshot alert/commitment/river/hint',
    html.includes('T-WEB-91 group count + stock')
    && html.includes("'×'+g.groups+' 組'")
    && !html.includes("replace(/承諾 \\d+ (違約|兌現)/g")
    && html.includes('T-WEB-111 full dual-grid')
    && html.includes('T-WEB-91 hint names the tool')
    && html.includes("scavenge:'拾荒遺跡（科技碎片）'")],
  ['T-WEB-94 ore is the rock (RimWorld natural wall)',
    html.includes('T-WEB-94 ore IS the rock')
    && html.includes('function drawOreVeins()')
    && html.includes('drawOreVeins(); // ore flecked into rock, clipped by dual kernel')
    && html.includes('oreSet.get((d.x+dx)')
    && html.includes('dualFieldAt(f.x,f.y,8)<0.5')
    && html.includes('T-WEB-94 ore is rock, not a drawable')
    && !html.includes('ore pocket: irregular socket blob')
    && !html.includes('half-sunk nuggets clustered')],
  ['T-WEB-95 snow mountain/ore/tracker screenshot',
    html.includes('snow cap')
    && !html.includes("rgba(226,234,242,0.99)")
    && html.includes('T-WEB-95 ore off rock')
    && html.includes('drawOreFleck(ORE_VEIN[d.k],f,false)')
    && html.includes('centre in cell, not corner')
    && html.includes('box-sizing:border-box;max-width:100%;overflow-wrap:anywhere')
    && html.includes('T-WEB-95 snow on canopy')
    && html.includes('ore is rock on minimap too')
    && html.includes('x:Math.floor(r.x),y:Math.floor(r.y)')],
  ['T-WEB-96 mountain ovals/alert flood/ruin box screenshot',
    html.includes('T-WEB-96 no oval array')
    && !html.includes("T*(1.5+bh),T*(0.7+bh*0.5)")
    && html.includes('T-WEB-96 direction/order-cancel is info')
    && !html.includes('const important=/方向改為')
    && html.includes('T-WEB-96 ruins read as ruins')
    && html.includes('可拾荒×')
    && !html.includes('ruins: dashed outline + label')],
  ['T-WEB-97 oasis visible + camera never past border',
    html.includes('function clampCam()')
    && html.includes('clampCam(); // T-WEB-97/99')
    && !html.includes('camX=Math.max(0,Math.min(snap?snap.w:100,camX))')],
  ['T-WEB-99 scroll background margin past border',
    html.includes('const MAP_MARGIN=4')
    && html.includes('Math.max(hw-MAP_MARGIN,Math.min(snap.w-hw+MAP_MARGIN,camX))')
    && html.includes('function drawScrollMargin()')
    && html.includes('drawScrollMargin(); // T-WEB-99')
    && html.includes('function drawScrollFrame()')
    && html.includes('drawScrollFrame(); // T-WEB-99')],
  ['T-WEB-100 oasis square frame/dots screenshot',
    html.includes('T-WEB-100 oasis grass fringe')
    && html.includes('T-WEB-100 dirt: seamless moist soil, no')
    && !html.includes("ctx.ellipse(px+T*(0.3+hsh*0.4),py+T*0.55,T*0.32,T*0.2,0,0,7)")
    && html.includes('desert: [[4,') // T-WEB-111 desert dual priority: sand base, oasis over it
    && html.includes('T-WEB-100 wide soft feather, no frame edge')
    && html.includes('T-WEB-100 minimap oasis not dark square')],
  ['T-WEB-98 desert screenshot rock square/rain/sand arcs/popup rule',
    html.includes('dualShapes')
    && !html.includes('function buildRockField()')
    && html.includes('T-WEB-98 dune ripples were 3-tile scratch arcs')
    && html.includes('T-WEB-98 no dangling vermillion rule')
    && !html.includes('#objpopup .objsel{border-bottom:2px')
    && html.includes('T-WEB-98 desert canopy dry tint')
    && html.includes('T-WEB-98 minimap rock not black blotches')],
  ['T-CORE-34 desert surface is sand not green',
    html.includes('T-CORE-34 sand surface (desert)')
    && html.includes("const desertMap=snap.map_type==='desert'")
    && html.includes('desert: [[4,')
    && !html.includes('function drawWaterField()')],
  ['T-CORE-35 desert sand label + oasis soil naming',
    html.includes('function terrainName(tc)')
    && html.includes("return '綠洲沃土'")
    && html.includes("return '綠洲草地'")
    && html.includes('不可播種，至綠洲沃土種植')
    && html.includes('terrainName(o.kind)')
    && !html.includes("return TERRAIN_INFO[o.kind].name")],
  ['T-CORE-28 mountain dual-grid silhouette not square (T-WEB-111)',
    html.includes('function stampDualGrid(')
    && html.includes('drawDualGridTerrain();')
    && html.includes('dualFieldAt(f.x,f.y,8)<0.5')
    && !html.includes("ctx.fillStyle='#776b5e';ctx.fillRect(px-0.6,py-0.6")],
  ['T-WEB-93 inspector social status toward others',
    html.includes('對其他人的社交狀態')
    && html.includes('p.relationships')
    && html.includes('好感${Math.round(r.affection)}')
    && html.includes('恩情${Math.round(r.debt)}')],
  ['T-CORE-29 bond/grudge labels in inspector',
    html.includes("r.bond==='married'?['配偶'")
    && html.includes("r.bond==='cohabiting'?['同居伴侶'")
    && html.includes("r.grudge?['憎恨'")],
  ['T-CORE-30 social memories inspector + topic',
    html.includes('T-CORE-30 inspector social memories')
    && html.includes('p.social_memories')
    && html.includes('記得的社交歷程')
    && html.includes("commitment_breached:'違約'")],
  ['T-CORE-25 coal higher-efficiency fuel',
    html.includes('煤是高效燃料，發電機優先燒煤，1 煤抵 3 木材')
    && html.includes('ob.fuel_coal')
    && !html.includes('燃料系統之後接')
    && !html.includes('燃料（木材）')],
  ['T-CORE-26 tutorial goal quests progress bar',
    html.includes('const hasGoal=s.goal_kind&&s.target>1')
    && html.includes('(s.progress||0)/s.target')],
  ['T-CORE-32 refugee source native/cryopod card',
    html.includes('REFUGEE_SOURCE_ZH')
    && html.includes("native:'原住民'")
    && html.includes("cryopod:'冷凍艙倖存者'")
    && html.includes('cryopod_vault')
    && html.includes('cryopod_thaw')
    && html.includes('來源：')],
  ['T-CORE-31 refugee story + gear preview card',
    html.includes('function refugeeStory(pv)')
    && html.includes('REFUGEE_ZH')
    && html.includes('隨身裝備：')
    && html.includes('背包物資：')
    && html.includes("BG_ZH[bgRaw]||bgRaw")],
  ['T-WEB-101 screenshot labels/ruin/caravan/tracker/berry',
    html.includes('function drawMapLabel(text,cx,topY,border)')
    && html.includes('capped pill beside the')
    && !html.includes("Math.max(11,T*0.55)+'px sans-serif';\n   const w=ctx.measureText(text).width+10")
    && html.includes('ruin rubble is GROUND')
    && html.includes('never on furniture/pawns')
    && html.includes('overlay segs doubled the grey walls')
    && html.includes('OBJSPRITES.caravan') // T-WEB-102 superseded goat crates
    && html.includes('memory-topic mention is info, not an alert')
    && html.includes('desert berry dry')
    && html.includes('bushes not identical clones')],
  ['T-WEB-104 resident temperature in clock pill + room temp popup',
    html.includes('function weatherShort(w)')
    && html.includes("const wxShort=weatherShort(snap.weather)")
    && html.includes("(wxShort?'　'+wxShort:'')")
    && html.includes("outTemp>=38?'#C85A44'")
    && html.includes('室內（')
    && html.includes("room.temp.toFixed(0)+'°C'")
    && !html.includes('室外溫度：')
    && weatherUi.ws[0]==='晴 32°C' && weatherUi.ws[1]==='雪 -4°C'
    && typeof weatherUi.ws[2]==='string' && typeof weatherUi.ws[3]==='string'],
  ['T-CORE-38/T-WEB-103 ruin repair-to-live + same-cell click cycling',
    html.includes("prefab:'ruin_restore'")
    && html.includes('>修復居住</button>') // T-WEB-106 short label
    && html.includes('function pickStack(x,y,fx,fy)')
    && html.includes('function cyclePick()')
    && pickTest.types[0]==='pawn'
    && pickTest.types[1]==='blueprint'
    && pickTest.types[2]==='object'
    && pickTest.types.includes('item')
    && pickTest.types.includes('zone')
    && pickTest.types[pickTest.types.length-1]==='terrain'
    && pickTest.firstPawn && pickTest.secondBp && pickTest.thirdObj
    && pickTest.stackBtn
    && (pickTest.ruinActs.includes('修復居住')
      || pickTest.ruinActs.includes('已修復')
      || pickTest.ruinActs.includes('修復施工中'))],
  ['T-WEB-105 oasis dual-grid + popup fit screenshot (T-WEB-111)',
    html.includes('function stampDualGrid(')
    && html.includes('desert: [[4,')
    && !html.includes('function drawOasisField()')
    && !html.includes("ctx.fillStyle='rgba(138,111,74,0.62)'")
    && html.includes('function fitObjPopup()')
    && html.includes('bottom=vh-72')
    && html.includes('el.innerHTML=h;fitObjPopup();')
    && !html.includes('藍圖已發布給全體')
    && html.includes('id="objcyc"') // T-WEB-106 cycle in header, supersedes pickcycle act button
    && html.includes('T-WEB-105 no orphan punctuation')],
  ['T-WEB-106 objpopup menu tidy: header/actions grid/info lines',
    html.includes('id="objhead"') && html.includes('id="objtitle"')
    && html.includes('#objacts{display:grid;grid-template-columns:1fr 1fr')
    && html.includes('#objacts button.prim{') && html.includes('#objacts button.danger{')
    && !html.includes('取消藍圖（退還材料）') && !html.includes('指定${label}（全體）')
    && !html.includes('拆除（地板保留') && !html.includes('開啟研究視窗')
    && pickTest.bpTitle.includes('藍圖')
    && /同格 \d+\/\d+/.test(pickTest.bpCyc)
    && pickTest.bpActs.includes('class="prim"') && pickTest.bpActs.includes('優先施工')
    && pickTest.bpActs.includes('class="danger"') && pickTest.bpActs.includes('>取消藍圖</button>')
    && !pickTest.bpActs.includes('同格') && !pickTest.bpActs.includes('藍圖已發布')
    && !pickTest.bpInfo.includes('<b>藍圖')
    && pickTest.bpInfo.includes('進度') && pickTest.bpInfo.includes('objenv')],
  ['T-WEB-107 close buttons one header row, no float/duplicate close',
    html.includes('.panelhead{position:sticky;top:-8px;z-index:4;display:flex;align-items:center')
    && html.includes('.panelhead h3{flex:1;min-width:0;margin:0!important;border:0;padding:0}')
    && html.includes("head.className='panelhead'")
    && html.includes("const PANEL_TITLES={savewin:'存檔'")
    && html.includes("[...PANEL_IDS,'tutorialwin']")
    && html.includes('<div class="panelhead"><b id="topbartitle" class="paneltitle">')
    && html.includes('#prodwin .prodhead .panelx{color:var(--ink-on-dark)')
    && html.includes('#settingsbody .embedded .panelx,#settingsbody .embedded .panelhead{display:none}')
    && html.includes('position:sticky;top:34px') // tabs stick below panelhead
    && !html.includes('>關閉</button>')], // no duplicate bottom close buttons
  ['T-WEB-108 animal species/product localized, no raw rabbit/wool',
    html.includes("egg:' 蛋',milk:' 牛奶',wool:' 羊毛'")
    && html.includes('(STOCK_ZH[a.product]||a.product).trim()')],
  ['T-I18N-03 animal names via central I18N.animal, no ANIMAL_ZH/raw fallback',
    html.includes("animal:{rabbit:'兔子',chicken:'雞',fox:'狐狸',deer:'鹿',goat:'山羊',wolf:'狼',unknown:'野生動物'}")
    && html.includes('function animalZh(k){return I18N.animal[k]||I18N.animal.unknown}')
    && !html.includes('ANIMAL_ZH')
    && html.includes("return '動物：'+animalZh(o.kind)")
    && html.includes('${animalZh(a.species)}')
    && html.includes('.replace(/\\b(rabbit|chicken|fox|deer|goat|wolf)\\b/g,(m,sp)=>animalZh(sp))')],
  ['T-WEB-109/111 every natural contact dual-grid, contour fields removed',
    html.includes('function dualShapes(water)')
    && html.includes('const DUAL_LAYERS')
    && !html.includes('function drawSoftNaturalEdges()')
    && !html.includes('function drawOasisField()')
    && !html.includes('function drawRockField()')
    && !html.includes('function drawWaterField()')],
  ['T-WEB-110 inspector 行動 tab, L3 off hides direction/AI, L2 stays',
    html.includes("tabBtn('ai','行動')") && !html.includes("tabBtn('ai','AI')")
    && html.includes("panel('ai',sec('行動',")
    && html.includes('function l3Enabled()')
    && (actionTabTest===null || (
      actionTabTest.offInfo.includes('>行動</button>')
      && actionTabTest.offInfo.includes('當前：')
      && actionTabTest.offInfo.includes('指揮官關係')
      && !actionTabTest.offInfo.includes('方向：優先取水補淨水')
      && !actionTabTest.offInfo.includes('方向影響')
      && !actionTabTest.offInfo.includes('AI 理由')
      && !actionTabTest.offInfo.includes('mock direction')
      && !actionTabTest.offActs.includes('AI 更新方向')
      && !actionTabTest.offActs.includes('清除方向')
      && actionTabTest.offActs.includes('取消命令')
      && actionTabTest.offActs.includes('指揮官對話')
      && actionTabTest.onInfo.includes('方向：優先取水補淨水')
      && actionTabTest.onInfo.includes('AI 理由')
      && actionTabTest.onActs.includes('AI 更新方向')
      && actionTabTest.onActs.includes('清除方向')))],
  ['T-CORE-39 group social: faction/work groups + cohesion + group log label',
    html.includes('所屬群體') && html.includes('凝聚力')
    && html.includes('群體社交（派系／工作群組）')
    && html.includes('participant_ids')
    && html.includes("group_chat:'群體聊天'")
    && Array.isArray(snap.social_groups)
    && snap.social_groups.every(g => g.kind && g.id
        && Array.isArray(g.members) && g.members.length >= 2
        && typeof g.cohesion === 'number')
    && (snap.pawns || []).every(q => Array.isArray(q.groups)
        && q.groups.every(g => g.members >= 2))], // T-WEB-111 1-person is not a group
  ['T-WEB-111 contact layer order: natural fill under transitions, built on top; no raw inspector ids',
    html.includes('T-WEB-111 FULL dual-grid')
    && html.indexOf('drawDualGridTerrain();')
       < html.indexOf('drawOreVeins(); // ore flecked')
    && html.indexOf('drawDualGridTerrain();')
       < html.indexOf('if(tc===2||tc===3||tc===8)drawTerrainTile(x,y,tc)')
    && html.includes('BG_ZH[p.background]')
    && !html.includes('${p.background||\'\'}')
    && html.includes("MOOD_ZH[m.key]||'其他因素'")
    && html.includes("'mood.clothing':'穿著衣物'")
    && html.includes('(p.groups||[]).filter(g=>g.members>=2)')
    && html.includes('white-space:nowrap">好感')],
  ['T-WEB-112 river: water dual-grid thresholds, deep blue-grey, tangent flow, world rivers, riverbank+bridge',
    html.includes('water?[0.28,0.42,0.5,0.68]:[0.16,0.32,0.5,0.78]')
    && html.includes('stampWaterField(ctx2,x0,y0,x1,y1,scale,ox,oy)')
    && html.includes("[5,'#5f8699','#87a9b5','#4a6f83']")
    && html.includes("[6,'#3d5a6e','#55788c','#2e4759']")
    && html.includes("[4,'#c9ae7d','#d3ba8a',null]")
    && html.includes("[7,'#e6edf4','#eef3f8',null]")
    && html.split("[9,'#8a7a52','#a08c5e',null]").length >= 3 // normal+desert riverbank layer
    && html.includes('function waterTangent(x,y)')
    && html.includes('tangent flow streaks')
    && html.includes('wm.rivers')
    && html.includes("confluence:'河流交匯處'")
    && html.includes("delta:'河流三角洲'")
    && html.includes("source:'河流源頭'")
    && html.includes("island:'河中島'")
    && html.includes("glacier:'冰川'")
    && html.includes("canyon:'峽谷'")
    && html.includes('riverFeatureZh(m)')
    && html.includes('riverFeatureZh(selSite)')
    && html.includes("9:{name:'河岸'")
    && html.includes('9:1.4')
    && html.includes("bridge:'橋樑'")
    && html.includes("42:{name:'橋樑'")
    && html.includes('function drawBridge(x,y)')
    && html.includes('drawBridge(x,y);return;} // T-WEB-112')],
  ['T-ART-10 appearance layers + head-ratio alignment + inspector dressing',
    html.includes('assets-js/appearance-sprites.js')
    && html.includes('function appearanceSprite(p,moving,dir)')
    && html.includes('APPEARANCE_SPRITES')
    && html.includes('APP_CHIN=[64,63,72,68,85,72,78,72]')
    && html.includes('function cycleAppearance(pawnId,field)')
    && html.includes("postJson('/pawn',{op:'set_appearance'")
    && html.includes('appearanceHtml(p)')],
  ['T-WEB-113 terrain render modes dual/edge settings switch',
    html.includes('function stampEdgeFade')
    && html.includes("localStorage.getItem('nuwa_terrain_mode')")
    && html.includes('data-tmode="dual"')
    && html.includes('data-tmode="edge"')
    && html.includes("terrainRenderMode==='edge'?stampEdgeFade:stampDualGrid")
    && html.includes('_terrainChunks={dual:new Map(),edge:new Map()}')
    && html.includes('continuous water depth field')],
  ['T-WEB-114 edge fade continuous land field (no per-tile fill/gradient rects/strata rows)',
    html.includes('continuous land field')
    && html.includes('contourBands(fieldOf(code),bands)')
    && !html.includes('fadeEdge(x,y,dx,dy')
    && !html.includes('for(const f of [0.3,0.58,0.84])')
    && html.includes('function stampWaterField')
    && html.includes('if(code===5||code===6)continue; // T-WEB-114 water field below')
    && html.includes('short dense dashes')
    && html.includes('len=0.26+hs2*0.2')],
  ['T-WEB-115 oasis/chunk band/bag/inspector/social label',
    html.includes('sand(4) is not water')
    && !html.includes('c===4?0.16')
    && html.includes('integer-snap')
    && html.includes('19:1.6')
    && html.includes('#inspector #acts{position:sticky')
    && html.includes("${lb}(${Math.round(r.affection)})")
    && html.includes("r.bond==='dating'")
    && html.includes("(m.count||1)>1")],
  ['assets-js split: script srcs, no inline base64, frames intact',
    html.includes('<script src="assets-js/tiles-assets.js">')
    && html.includes('<script src="assets-js/animal-frames.js">')
    && html.includes('<script src="assets-js/frames-sprites.js">')
    && html.includes('<script src="assets-js/char-frames-0.js">')
    && html.includes('<script src="assets-js/char-frames-3.js">')
    && !html.includes('data:image')
    && charSelTest.frames128 && charSelTest.tilesAssets],
];
let fail = 0;
for (const [name, ok] of checks) {
  console.log((ok ? 'ok   ' : 'FAIL ') + name);
  if (!ok) fail++;
}
console.log('drawCalls', drawCalls, 'cam', state.camX, state.camY);
if (fail) process.exit(1);
console.log('ALL OK');
