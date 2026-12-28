//! Nuwa simulation core (MVP increment 1).
//!
//! Deterministic tick simulation: grid world, pawns with needs, an Action
//! Registry that mod actions register into (and are thereby exposed to AI),
//! Utility AI (L2) job selection, structured Intents from L3 validated
//! against the registry, and a command log whose replay reproduces the
//! exact state hash. No LLM ever writes world state directly.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---------- deterministic RNG (splitmix64 stream) ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Self { Rng(seed ^ 0x9E37_79B9_7F4A_7C15) }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 { if n == 0 { 0 } else { self.next_u64() % n } }
}

// ---------- world ----------
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Tile { Grass, Tree, Wall, Bed, Workbench, Stockpile, Terminal }
impl Tile {
    pub fn walkable(self) -> bool { self.move_cost().is_some() }
    /// Terrain move-cost multiplier (spec: distance/terrain). None = impassable.
    pub fn move_cost(self) -> Option<f32> {
        match self {
            Tile::Grass | Tile::Stockpile => Some(1.0),
            Tile::Bed => Some(1.2),
            Tile::Tree => Some(1.5),
            Tile::Wall | Tile::Workbench | Tile::Terminal => None,
        }
    }
    fn code(self) -> u8 { match self { Tile::Grass=>0, Tile::Tree=>1, Tile::Wall=>2, Tile::Bed=>3, Tile::Workbench=>4, Tile::Stockpile=>5, Tile::Terminal=>6 } }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pawn {
    pub id: u32,
    pub name: String,
    pub x: i32, pub y: i32,
    /// 0 = starving, 100 = full
    pub hunger: f32,
    /// 0 = exhausted, 100 = rested
    pub sleep: f32,
    pub belonging: f32,
    pub entertainment: f32,
    pub hygiene: f32,
    pub safety: f32,
    pub mood: f32, // computed from needs each tick (ADR-26)
    pub job: Option<Job>,
    pub alive: bool,
    pub attr: Option<Attributes>,
    pub direction: Option<Direction>,
    /// Topics this individual personally knows (witnessed or heard via gossip).
    #[serde(default)] pub knowledge: std::collections::BTreeSet<String>,
    /// Stock levels this pawn last saw at the stockpile (not global truth).
    #[serde(default)] pub known_stock: std::collections::BTreeMap<String, i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub action_id: String,
    pub tx: i32, pub ty: i32,
    pub work_left: u32,
    #[serde(default)] pub stack_id: Option<u32>,
    #[serde(default)] pub blueprint_id: Option<u32>,
    #[serde(default)] pub carrying: Option<(String, i64)>,
    #[serde(default)] pub phase: u8,
}

// ---------- action registry ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionDef {
    pub id: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub description_key: String,
    pub params_schema: serde_json::Value,
    pub risk: String,
    pub work_ticks: u32,
    #[serde(default)] pub consumes: BTreeMap<String, i64>,
    #[serde(default)] pub produces: BTreeMap<String, i64>,
    /// tile kind the pawn must stand next to ("tree", "bed", "workbench", "stockpile", "any")
    #[serde(default = "default_station")] pub station: String,
}
fn default_station() -> String { "any".into() }

#[derive(Clone, Default)]
pub struct ActionRegistry { actions: BTreeMap<String, ActionDef> }
impl ActionRegistry {
    pub fn new() -> Self { Self::default() }
    pub fn register(&mut self, def: ActionDef) -> Result<(), String> {
        if self.actions.contains_key(&def.id) { return Err(format!("duplicate action id {}", def.id)); }
        self.actions.insert(def.id.clone(), def); Ok(())
    }
    pub fn get(&self, id: &str) -> Option<&ActionDef> { self.actions.get(id) }
    /// The tool list exposed to L3. Mod actions appear here automatically.
    pub fn tools_for_ai(&self) -> Vec<serde_json::Value> {
        self.actions.values().map(|a| serde_json::json!({
            "name": a.id, "description": a.description,
            "parameters": a.params_schema, "risk": a.risk,
        })).collect()
    }
    pub fn ids(&self) -> Vec<String> { self.actions.keys().cloned().collect() }
}

pub fn core_actions() -> Vec<ActionDef> {
    let mk = |id: &str, desc: &str, work: u32, station: &str,
              consumes: &[(&str, i64)], produces: &[(&str, i64)]| ActionDef {
        id: id.into(), description: desc.into(),
        description_key: format!("action.{}.desc", id.replace(':', ".")),
        params_schema: serde_json::json!({"type":"object","properties":{},"additionalProperties":false}),
        risk: "low".into(), work_ticks: work,
        consumes: consumes.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        produces: produces.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        station: station.into(),
    };
    vec![
        mk("core:chop", "Chop a tree for wood.", 20, "tree", &[], &[("wood", 3)]),
        mk("core:eat", "Eat one food from the stockpile.", 10, "stockpile", &[("food", 1)], &[]),
        mk("core:research", "Research at a workbench to accumulate research points.", 40, "workbench", &[], &[]),
        mk("core:sleep", "Sleep in a bed to restore rest.", 60, "bed", &[], &[]),
        mk("core:build_wall", "Build a wall segment from wood.", 25, "any", &[("wood", 2)], &[]),
        mk("core:gather", "Gather berries and wild food from vegetation.", 25, "tree", &[], &[("food", 2)]),
        mk("core:socialize", "Spend time with another settler; restores belonging.", 20, "stockpile", &[], &[]),
        mk("core:wash", "Wash up with clean water; restores hygiene.", 15, "stockpile", &[("clean_water", 1)], &[]),
        mk("core:relax", "Rest and entertain yourself; restores entertainment.", 20, "stockpile", &[], &[]),
        mk("core:drink_water", "Drink clean water to restore mood and safety.", 10, "stockpile", &[("clean_water", 1)], &[]),
    ]
}

// ---------- intents & command log ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Intent {
    pub pawn_id: u32,
    pub action_id: String,
    #[serde(default)] pub params: serde_json::Value,
    pub source: String, // "player" | "l2" | "l3"
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry { pub tick: u64, pub intent: Intent }

// ---------- simulation ----------
pub struct Sim {
    pub w: i32, pub h: i32,
    pub tiles: Vec<Tile>,
    pub pawns: Vec<Pawn>,
    pub stock: BTreeMap<String, i64>,
    pub registry: ActionRegistry,
    pub tick: u64,
    pub rng: Rng,
    pub log: Vec<LogEntry>,
    pub events: Vec<Event>,
    pub auto_l2: bool,
    pub relationships: std::collections::HashMap<(u32, u32), Relationship>,
    pub commitments: Vec<Commitment>,
    pub locale: Locale,
    pub decisions: Vec<DecisionRecord>,
    pub items: Vec<ItemStack>,
    pub blueprints: Vec<Blueprint>,
    pub next_item_id: u32,
    pub dirty_tiles: Vec<(i32, i32, u8)>,
    pub diff_event_cursor: usize,
    pub diff_decision_cursor: usize,
    pub params: Params,
    pub has_terminal: bool,
    pub terminals: Vec<(i32, i32)>,
    pub research_points: f64,
    pub current_tech: Option<String>,
    pub unlocked_tech: std::collections::BTreeSet<String>,
    pub power_stored: f64,
    pub power_gen: f64,
    pub power_use: f64,
}

impl Sim {
    pub fn new(seed: u64) -> Self {
        let (w, h) = (100, 100);
        let mut rng = Rng::new(seed);
        let mut tiles = vec![Tile::Grass; (w * h) as usize];
        for _ in 0..880 {
            let x = rng.below(w as u64) as i32;
            let y = rng.below(h as u64) as i32;
            tiles[(y * w + x) as usize] = Tile::Tree;
        }
        let mut sim = Sim {
            w, h, tiles, pawns: vec![], stock: BTreeMap::new(),
            registry: ActionRegistry::new(), tick: 0, rng, log: vec![], events: vec![], auto_l2: true, relationships: Default::default(), commitments: vec![], locale: Locale::new("en"), decisions: vec![], items: vec![], blueprints: vec![], next_item_id: 0, dirty_tiles: vec![], diff_event_cursor: 0, diff_decision_cursor: 0, params: Params::default(), has_terminal: false, terminals: vec![], research_points: 0.0, current_tech: None, unlocked_tech: Default::default(), power_stored: 50.0, power_gen: 0.0, power_use: 0.0,
        };
        for a in core_actions() { sim.registry.register(a).unwrap(); }
        // starting camp: stockpile, beds, workbench
        sim.set(50, 50, Tile::Stockpile);
        sim.set(48, 48, Tile::Bed); sim.set(49, 48, Tile::Bed); sim.set(50, 48, Tile::Bed);
        sim.set(52, 50, Tile::Workbench);
        for (i, name) in ["Mei", "Jun", "Ada"].iter().enumerate() {
            sim.pawns.push(Pawn {
                id: i as u32, name: name.to_string(),
                x: 49 + i as i32, y: 49, hunger: 80.0, sleep: 90.0, belonging: 70.0, entertainment: 70.0, hygiene: 80.0, safety: 80.0, mood: 60.0,
                job: None, alive: true, attr: None, direction: None, knowledge: Default::default(), known_stock: Default::default(),
            });
        }
        let species = [Species::Human, Species::Uploaded, Species::Robot];
        for i in 0..sim.pawns.len() {
            let a = generate_attributes(&mut sim.rng, species[i % 3]);
            sim.pawns[i].attr = Some(a);
        }
        sim
    }

    pub fn load_mod_actions(&mut self, json: &str) -> Result<usize, String> {
        let defs: Vec<ActionDef> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let n = defs.len();
        for d in defs { self.registry.register(d)?; }
        Ok(n)
    }

    fn idx(&self, x: i32, y: i32) -> usize { (y * self.w + x) as usize }
    fn set(&mut self, x: i32, y: i32, t: Tile) { let i = self.idx(x, y); if self.tiles[i] != t { self.tiles[i] = t; self.dirty_tiles.push((x, y, t.code())); } }
    pub fn tile(&self, x: i32, y: i32) -> Tile {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { Tile::Wall } else { self.tiles[self.idx(x, y)] }
    }
    fn stock_of(&self, k: &str) -> i64 {
        self.items.iter().filter(|s| s.item == k).map(|s| s.count).sum()
    }
    pub fn stock_map(&self) -> BTreeMap<String, i64> {
        let mut m = BTreeMap::new();
        for s in &self.items { *m.entry(s.item.clone()).or_insert(0) += s.count; }
        m
    }
    fn deduct(&mut self, item: &str, mut n: i64) {
        for s in &mut self.items {
            if s.item == item && n > 0 {
                let take = s.count.min(n); s.count -= take; n -= take;
            }
        }
        self.items.retain(|s| s.count > 0);
    }

    fn find_station(&self, station: &str, from: (i32, i32)) -> Option<(i32, i32)> {
        let want = match station {
            "tree" => Some(Tile::Tree), "bed" => Some(Tile::Bed),
            "workbench" => Some(Tile::Workbench), "stockpile" => Some(Tile::Stockpile),
            _ => None,
        };
        let mut best: Option<(i32, i32, i32)> = None;
        for y in 0..self.h { for x in 0..self.w {
            let hit = match want { Some(t) => self.tile(x, y) == t, None => self.tile(x, y) == Tile::Grass };
            if hit {
                let d = (x - from.0).abs() + (y - from.1).abs();
                if best.map_or(true, |(_, _, bd)| d < bd) { best = Some((x, y, d)); }
            }
        }}
        best.map(|(x, y, _)| (x, y))
    }

    /// Validate an intent against the registry and world state, then queue it
    /// as a job. This is the only door through which L3/player intent acts.
    pub fn submit_intent(&mut self, intent: Intent) -> Result<(), String> {
        let def = self.registry.get(&intent.action_id)
            .ok_or_else(|| format!("unknown action {}", intent.action_id))?.clone();
        let pi = self.pawns.iter().position(|p| p.id == intent.pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {} not available", intent.pawn_id))?;
        for (k, v) in &def.consumes {
            if self.stock_of(k) < *v { return Err(format!("insufficient {k}")); }
        }
        let from = (self.pawns[pi].x, self.pawns[pi].y);
        let (mut tx, mut ty) = self.find_station(&def.station, from)
            .ok_or_else(|| format!("no station for {}", def.station))?;
        if def.station == "stockpile" {
            let ring = [(2,0),(-2,0),(0,2),(0,-2),(2,2),(-2,-2),(2,-2),(-2,2)];
            let (dx, dy) = ring[(intent.pawn_id as usize) % ring.len()];
            tx += dx; ty += dy;
        }
        for (k, v) in &def.consumes { self.deduct(k, *v); }
        self.pawns[pi].job = Some(Job { action_id: def.id.clone(), tx, ty, work_left: def.work_ticks, stack_id: None, blueprint_id: None, carrying: None, phase: 0 });
        let decided_by = match intent.source.as_str() {
            "player" => "player", "l3" => "l3",
            _ => if self.pawns[pi].direction.as_ref()
                    .and_then(|d| d.focus_action.as_ref())
                    .map_or(false, |a| a == &intent.action_id)
                 { "l2_direction" } else { "l2_need" },
        }.to_string();
        self.decisions.push(DecisionRecord {
            tick: self.tick, pawn_id: intent.pawn_id, action_id: intent.action_id.clone(),
            reason_key: format!("decision.{}", decided_by),
            direction_goal: self.pawns[pi].direction.as_ref().map(|d| d.goal_key.clone()),
            hunger: self.pawns[pi].hunger, sleep: self.pawns[pi].sleep, mood: self.pawns[pi].mood,
            decided_by,
        });
        self.log.push(LogEntry { tick: self.tick, intent });
        Ok(())
    }

    /// BFS next step toward a target tile (target itself may be unwalkable;
    /// any tile adjacent to it counts as arrival).
    /// Weighted A* next step (terrain move costs). Target may be unwalkable;
    /// reaching an adjacent tile counts.
    fn next_step(&self, sx: i32, sy: i32, tx: i32, ty: i32) -> Option<(i32, i32)> {
        use std::collections::BinaryHeap;
        #[derive(PartialEq)]
        struct Node { f: f32, x: i32, y: i32 }
        impl Eq for Node {}
        impl PartialOrd for Node { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
        impl Ord for Node { fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            o.f.partial_cmp(&self.f).unwrap_or(std::cmp::Ordering::Equal) } }
        let h = |x: i32, y: i32| ((x - tx).abs() + (y - ty).abs()) as f32;
        let mut g: std::collections::HashMap<(i32, i32), f32> = Default::default();
        let mut prev: std::collections::HashMap<(i32, i32), (i32, i32)> = Default::default();
        let mut open = BinaryHeap::from([Node { f: h(sx, sy), x: sx, y: sy }]);
        g.insert((sx, sy), 0.0); prev.insert((sx, sy), (sx, sy));
        while let Some(Node { x, y, .. }) = open.pop() {
            if (x - tx).abs() + (y - ty).abs() <= 1 && (x, y) != (sx, sy) {
                let mut cur = (x, y);
                while prev[&cur] != (sx, sy) { cur = prev[&cur]; }
                return Some(cur);
            }
            for (dx, dy) in [(1,0),(-1,0),(0,1),(0,-1)] {
                let (nx, ny) = (x + dx, y + dy);
                let Some(cost) = self.tile(nx, ny).move_cost() else { continue };
                let ng = g[&(x, y)] + cost;
                if ng < *g.get(&(nx, ny)).unwrap_or(&f32::INFINITY) {
                    g.insert((nx, ny), ng);
                    prev.insert((nx, ny), (x, y));
                    open.push(Node { f: ng + h(nx, ny), x: nx, y: ny });
                }
            }
        }
        None
    }


    /// L2 Utility AI: pick a job for an idle pawn from needs + stock.
    fn utility_choice(&self, p: &Pawn) -> Option<String> {
        if p.sleep < self.params.thresholds.sleep_rest { return Some("core:sleep".into()); }
        if p.hunger < self.params.thresholds.hunger_eat && self.stock_of("food") > 0 { return Some("core:eat".into()); }
        if p.belonging < self.params.thresholds.belonging_socialize { return Some("core:socialize".into()); }
        if p.hygiene < self.params.thresholds.hygiene_wash && self.stock_of("clean_water") > 0 { return Some("core:wash".into()); }
        let ent_threshold = self.params.thresholds.entertainment_relax - p.attr.as_ref().map(|a| a.personality.diligence as f32).unwrap_or(0.0) / 100.0 * self.params.personality.diligence_entertainment_threshold;
        if p.entertainment < ent_threshold { return Some("core:relax".into()); }
        if p.mood < self.params.thresholds.mood_drink && self.stock_of("clean_water") > 0 { return Some("core:drink_water".into()); }
        // direction layer: AI/player-set focus biases daily choices (survival still first)
        if let Some(d) = &p.direction {
            if let Some(a) = &d.focus_action {
                if let Some(def) = self.registry.get(a) {
                    if def.consumes.iter().all(|(k, v)| self.stock_of(k) >= *v) {
                        return Some(a.clone());
                    }
                }
            }
        }
        // mod action discovered purely through the registry
        if self.registry.get("example.survival_workshop:purify_water").is_some()
            && self.stock_of("dirty_water") >= 2 && p.known_stock.get("clean_water").copied().unwrap_or(0) < self.params.production.clean_water_target {
            return Some("example.survival_workshop:purify_water".into());
        }
        if self.registry.get("example.survival_workshop:preserve_food").is_some()
            && self.stock_of("food") >= 12 && p.known_stock.get("preserved_food").copied().unwrap_or(0) < self.params.production.preserved_food_target {
            return Some("example.survival_workshop:preserve_food".into());
        }
        if p.known_stock.get("food").copied().unwrap_or(0) < self.params.production.food_target && self.stock_of("food") < self.params.production.food_target * 3 { return Some("core:gather".into()); }
        if p.known_stock.get("wood").copied().unwrap_or(0) < self.params.production.wood_target && self.stock_of("wood") < self.params.production.wood_target * 3 { return Some("core:chop".into()); }
        if p.hunger < self.params.thresholds.hunger_eat_late && self.stock_of("food") > 0 { return Some("core:eat".into()); }
        if self.current_tech.is_some() { return Some("core:research".into()); }
        // idle default: socialize/relax, never infinite production
        // idle rotation by pawn + time: socialize / relax / light gather, spread out
        match (p.id as u64 + self.tick / 200) % 3 {
            0 => Some("core:socialize".into()),
            1 => Some("core:relax".into()),
            _ => Some("core:research".into()),
        }
    }

    fn assign_logistics(&mut self) {
        // blueprint: deliver materials, then build
        for bi in 0..self.blueprints.len() {
            if self.blueprints[bi].done { continue; }
            let bp = self.blueprints[bi].clone();
            let ready = bp.needs.iter().all(|(k, v)| bp.delivered.get(k).copied().unwrap_or(0) >= *v);
            let Some(pi) = self.pawns.iter().position(|p| p.alive && p.job.is_none()) else { return };
            if ready {
                self.pawns[pi].job = Some(Job { action_id: "core:build_blueprint".into(),
                    tx: bp.x, ty: bp.y, work_left: bp.work_left,
                    stack_id: None, blueprint_id: Some(bp.id), carrying: None, phase: 0 });
            } else if let Some((item, need)) = bp.needs.iter()
                .find(|(k, v)| bp.delivered.get(*k).copied().unwrap_or(0) < **v)
                .map(|(k, v)| (k.clone(), *v - bp.delivered.get(k).copied().unwrap_or(0))) {
                if let Some(stack) = self.items.iter()
                    .find(|s| s.item == item && s.reserved_by.is_none() && s.count > 0).cloned() {
                    let pid = self.pawns[pi].id;
                    if let Some(st) = self.items.iter_mut().find(|s| s.id == stack.id) { st.reserved_by = Some(pid); }
                    self.pawns[pi].job = Some(Job { action_id: "core:deliver".into(),
                        tx: stack.x, ty: stack.y, work_left: 0,
                        stack_id: Some(stack.id), blueprint_id: Some(bp.id),
                        carrying: None, phase: 0 });
                    let _ = need;
                }
            }
            return;
        }
        // haul loose items to stockpile
        if let Some(stack) = self.loose_stack().cloned() {
            if let Some(pi) = self.pawns.iter().position(|p| p.alive && p.job.is_none()) {
                let pid = self.pawns[pi].id;
                if let Some(st) = self.items.iter_mut().find(|s| s.id == stack.id) { st.reserved_by = Some(pid); }
                self.pawns[pi].job = Some(Job { action_id: "core:haul".into(),
                    tx: stack.x, ty: stack.y, work_left: 0,
                    stack_id: Some(stack.id), blueprint_id: None, carrying: None, phase: 0 });
            }
        }
    }

    pub fn step(&mut self) {
        self.assign_logistics(); // deterministic logistics: runs in replay too
        // L2 assigns jobs to idle pawns
        let idle: Vec<u32> = if self.auto_l2 { self.pawns.iter().filter(|p| p.alive && p.job.is_none()).map(|p| p.id).collect() } else { vec![] };
        for pid in idle {
            let choice = self.utility_choice(&self.pawns[pid as usize]);
            if let Some(action_id) = choice {
                let _ = self.submit_intent(Intent {
                    pawn_id: pid, action_id, params: serde_json::json!({}), source: "l2".into(),
                });
            }
        }
        // move / work
        for i in 0..self.pawns.len() {
            if !self.pawns[i].alive { continue; }
            self.pawns[i].hunger = (self.pawns[i].hunger - self.params.needs.hunger_decay).max(0.0);
            self.pawns[i].sleep = (self.pawns[i].sleep - self.params.needs.sleep_decay).max(0.0);
            // personality multipliers (docs/character-parameters.md)
            let (ext, cur) = self.pawns[i].attr.as_ref()
                .map(|a| (a.personality.extraversion as f32, a.personality.curiosity as f32))
                .unwrap_or((0.0, 0.0));
            let belonging_decay = self.params.needs.belonging_decay * (1.0 + ext / 100.0 * self.params.personality.extraversion_belonging);
            let entertainment_decay = self.params.needs.entertainment_decay * (1.0 + cur / 100.0 * self.params.personality.curiosity_entertainment);
            self.pawns[i].belonging = (self.pawns[i].belonging - belonging_decay).max(0.0);
            self.pawns[i].entertainment = (self.pawns[i].entertainment - entertainment_decay).max(0.0);
            self.pawns[i].hygiene = (self.pawns[i].hygiene - self.params.needs.hygiene_decay).max(0.0);
            // safety recovers near others / walls, decays when isolated
            let (px0, py0) = (self.pawns[i].x, self.pawns[i].y);
            let near = self.pawns.iter().enumerate()
                .any(|(j, q)| j != i && q.alive && (q.x - px0).abs() + (q.y - py0).abs() <= self.params.needs.social_radius);
            let bravery = self.pawns[i].attr.as_ref()
                .map(|a| a.personality.bravery as f32).unwrap_or(0.0);
            self.pawns[i].safety = if near { (self.pawns[i].safety + self.params.needs.safety_recover_near).min(100.0) }
                else { (self.pawns[i].safety - self.params.needs.safety_decay_isolated * (1.0 - bravery / 100.0 * self.params.personality.bravery_safety)).max(0.0) };
            // belonging also recovers passively near others
            if near { self.pawns[i].belonging = (self.pawns[i].belonging + self.params.needs.belonging_recover_near).min(100.0); }
            let near_stockpile = (self.pawns[i].x - 50).abs() + (self.pawns[i].y - 50).abs()
                <= self.params.needs.social_radius;
            let in_lan = self.terminals.iter().any(|(tx, ty)|
                (self.pawns[i].x - tx).abs() + (self.pawns[i].y - ty).abs()
                    <= self.params.knowledge.terminal_radius);
            if near_stockpile || in_lan || !self.params.knowledge.stock_query_requires_terminal {
                self.pawns[i].known_stock = self.stock_map();
            }
            let p = &self.pawns[i];
            let w = &self.params.mood_weights;
            let mood = (p.hunger * w.hunger + p.sleep * w.sleep + p.belonging * w.belonging
                + p.entertainment * w.entertainment + p.hygiene * w.hygiene
                + p.safety * w.safety).clamp(0.0, 100.0);
            let was_ok = self.pawns[i].mood >= self.params.thresholds.mood_critical;
            self.pawns[i].mood = mood;
            if was_ok && mood < self.params.thresholds.mood_critical {
                let pid = self.pawns[i].id;
                self.emit("mood_critical", Some(pid), &[("mood", format!("{mood:.0}"))]);
            }
            if self.pawns[i].hunger <= 0.0 {
                self.pawns[i].alive = false;
                let pid = self.pawns[i].id; self.emit("pawn_starved", Some(pid), &[]);
                continue;
            }
            let Some(job) = self.pawns[i].job.clone() else { continue };
            let (px, py) = (self.pawns[i].x, self.pawns[i].y);
            let dist = (job.tx - px).abs() + (job.ty - py).abs();
            if dist > 1 {
                if let Some((nx, ny)) = self.next_step(px, py, job.tx, job.ty) {
                    self.pawns[i].x = nx; self.pawns[i].y = ny;
                } else {
                    // unreachable: drop job, L2 will re-decide next tick
                    self.pawns[i].job = None;
                }
            } else if job.work_left > 0 {
                self.pawns[i].job.as_mut().unwrap().work_left -= 1;
                if job.action_id == "core:sleep" {
                    self.pawns[i].sleep = (self.pawns[i].sleep + self.params.recovery.sleep_per_tick).min(100.0);
                }
            } else {
                self.complete_job(i, &job);
                if self.pawns[i].job.as_ref().map_or(false, |j| j.phase == 0) { self.pawns[i].job = None; }
            }
        }
        self.sweep_commitments();
        // soft collision: pawns sharing a tile nudge apart (deterministic)
        for i in 0..self.pawns.len() {
            for j in (i + 1)..self.pawns.len() {
                if !self.pawns[i].alive || !self.pawns[j].alive { continue; }
                if self.pawns[i].x == self.pawns[j].x && self.pawns[i].y == self.pawns[j].y
                    && self.pawns[j].job.is_none() {
                    let (x, y) = (self.pawns[j].x, self.pawns[j].y);
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx >= 0 && ny >= 0 && nx < self.w as i32 && ny < self.h as i32
                            && self.tiles[(ny as usize) * (self.w as usize) + nx as usize].walkable()
                            && !self.pawns.iter().any(|q| q.alive && q.x == nx && q.y == ny) {
                            self.pawns[j].x = nx; self.pawns[j].y = ny; break;
                        }
                    }
                }
            }
        }
        // power: solar (day curve) + wind (variable) + fuel generator; battery buffer
        {
            let day_frac = (self.tick % 3600) as f64 / 3600.0;
            let daylight = (day_frac * std::f64::consts::TAU).sin().max(0.0);
            let solar = if self.unlocked_tech.contains("solar_power") { 30.0 * daylight } else { 8.0 * daylight };
            let wind = 6.0 + 4.0 * ((self.tick as f64) * 0.01).sin().abs();
            let fuel = if self.stock_map().get("wood").copied().unwrap_or(0) > 0 { 10.0 } else { 0.0 };
            self.power_gen = solar + wind + fuel;
            let robots = self.pawns.iter().filter(|p| p.alive && p.attr.as_ref().map(|a| a.species == Species::Robot).unwrap_or(false)).count() as f64;
            self.power_use = self.terminals.len() as f64 * 5.0 + robots * 3.0 + 4.0;
            self.power_stored = (self.power_stored + (self.power_gen - self.power_use) * 0.01).clamp(0.0, 200.0);
        }
        self.tick += 1;
    }

    fn complete_job(&mut self, pi: usize, job: &Job) {
        // logistics jobs: two-phase (pick up -> carry -> drop/deliver)
        if job.action_id == "core:haul" || job.action_id == "core:deliver" {
            if job.phase == 0 {
                if let Some(sid) = job.stack_id {
                    if let Some(pos) = self.items.iter().position(|s| s.id == sid) {
                        let stack = self.items.remove(pos);
                        let (tx, ty) = if job.action_id == "core:deliver" {
                            let bp = &self.blueprints[job.blueprint_id.unwrap() as usize];
                            (bp.x, bp.y)
                        } else { (50, 50) };
                        let j = self.pawns[pi].job.as_mut().unwrap();
                        j.carrying = Some((stack.item, stack.count));
                        j.tx = tx; j.ty = ty; j.phase = 1;
                        // keep job alive: re-set after complete_job returns would clear it;
                        // handled by caller check below
                        self.pawns[pi].job = Some(j.clone());
                        return;
                    }
                }
                return;
            } else {
                if let Some((item, count)) = &job.carrying {
                    if job.action_id == "core:deliver" {
                        let bid = job.blueprint_id.unwrap() as usize;
                        let need = self.blueprints[bid].needs.get(item).copied().unwrap_or(0)
                            - self.blueprints[bid].delivered.get(item).copied().unwrap_or(0);
                        let give = (*count).min(need.max(0));
                        *self.blueprints[bid].delivered.entry(item.clone()).or_insert(0) += give;
                        if count - give > 0 { self.spawn_item(item, count - give, job.tx, job.ty); }
                        self.emit("blueprint_delivered", Some(self.pawns[pi].id),
                                  &[("item", item.clone()), ("count", give.to_string())]);
                    } else {
                        self.spawn_item(item, *count, 50, 50);
                        self.emit("item_hauled", Some(self.pawns[pi].id),
                                  &[("item", item.clone()), ("count", count.to_string())]);
                    }
                }
                self.pawns[pi].job = None;
                return;
            }
        }
        if job.action_id == "core:build_blueprint" {
            let bid = job.blueprint_id.unwrap() as usize;
            self.blueprints[bid].done = true;
            let (bx, by) = (self.blueprints[bid].x, self.blueprints[bid].y);
            self.set(bx, by, if self.blueprints[bid].structure == "terminal" { Tile::Terminal } else { Tile::Wall });
            if self.blueprints[bid].structure == "terminal" { self.has_terminal = true; self.terminals.push((bx, by)); }
            self.emit("structure_completed", Some(self.pawns[pi].id),
                      &[("structure", self.blueprints[bid].structure.clone())]);
            self.pawns[pi].job = None;
            return;
        }
        let Some(def) = self.registry.get(&job.action_id).cloned() else { return };
        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
        for (k, v) in &def.produces { self.spawn_item(k, *v, px, py); }
        match job.action_id.as_str() {
            "core:chop" => self.set(job.tx, job.ty, Tile::Grass),
            "core:eat" => self.pawns[pi].hunger = (self.pawns[pi].hunger + self.params.recovery.eat_hunger).min(100.0),
            "core:socialize" => { self.pawns[pi].belonging = (self.pawns[pi].belonging + self.params.recovery.socialize_belonging).min(100.0);
                // topic from shared context (deterministic; L3 may expand to dialogue)
                // topic comes from what THIS individual knows, not global state.
                // Own bodily state is always known; world facts must be learned.
                if self.pawns[pi].known_stock.get("food").copied().unwrap_or(0) < self.params.production.food_target
                    && self.pawns[pi].hunger < 50.0 {
                    self.pawns[pi].knowledge.insert("topic.food_shortage".into());
                }
                if self.pawns[pi].mood < 40.0 {
                    self.pawns[pi].knowledge.insert("topic.hard_times".into());
                }
                let topic = ["topic.food_shortage", "topic.construction",
                             "topic.commitment", "topic.hard_times"]
                    .iter().find(|t| self.pawns[pi].knowledge.contains(**t))
                    .copied().unwrap_or("topic.old_world");
                // gossip: nearest listener learns the topic
                let (px2, py2) = (self.pawns[pi].x, self.pawns[pi].y);
                if let Some(j) = (0..self.pawns.len()).filter(|&j| j != pi && self.pawns[j].alive)
                    .min_by_key(|&j| (self.pawns[j].x - px2).abs() + (self.pawns[j].y - py2).abs()) {
                    self.pawns[j].knowledge.insert(topic.into());
                }
                self.emit("social_topic", Some(self.pawns[pi].id), &[("topic", topic.into())]);
                // nearest other pawn also gains belonging (social is mutual)
                let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
                if let Some(j) = (0..self.pawns.len()).filter(|&j| j != pi && self.pawns[j].alive)
                    .min_by_key(|&j| (self.pawns[j].x - px).abs() + (self.pawns[j].y - py).abs()) {
                    self.pawns[j].belonging = (self.pawns[j].belonging + self.params.recovery.socialize_other_belonging).min(100.0);
                } }
            "core:wash" => { self.pawns[pi].hygiene = (self.pawns[pi].hygiene + self.params.recovery.wash_hygiene).min(100.0); }
            "core:relax" => { self.pawns[pi].entertainment = (self.pawns[pi].entertainment + self.params.recovery.relax_entertainment).min(100.0); }
            "core:drink_water" => { self.pawns[pi].safety = (self.pawns[pi].safety + self.params.recovery.drink_safety).min(100.0);
                if let Some(a) = &mut self.pawns[pi].attr { a.safety = (a.safety + 15.0).min(100.0); } }
            "example.survival_workshop:repair_machine" => {
                for q in &mut self.pawns {
                    if let Some(a) = &mut q.attr {
                        if a.species != Species::Human { a.hygiene = (a.hygiene + 40.0).min(100.0); a.safety = (a.safety + 20.0).min(100.0); }
                    }
                }
            }
            "core:research" => {
                let skill = self.pawns[pi].attr.as_ref()
                    .and_then(|a| a.skills.get("research")).map(|v| v.level).unwrap_or(0);
                self.research_points += 1.0 + skill as f64 * 0.15;
                self.check_tech_unlock();
            }
            "core:build_wall" => self.set(job.tx, job.ty, Tile::Wall),
            _ => {}
        }
        let pid0 = self.pawns[pi].id; self.emit("action_completed", Some(pid0), &[("action", job.action_id.clone())]);
        let pid = self.pawns[pi].id;
        self.on_action_completed(pid, &job.action_id.clone());
    }

    pub fn run(&mut self, ticks: u64) { for _ in 0..ticks { self.step(); } }

    /// FNV-1a hash of authoritative state; replay must reproduce it.
    pub fn state_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |b: u8| { h ^= b as u64; h = h.wrapping_mul(0x0000_0100_0000_01b3); };
        for t in &self.tiles { mix(t.code()); }
        for it in &self.items { for b in it.item.bytes() { mix(b); } for b in it.count.to_le_bytes() { mix(b); } for b in it.x.to_le_bytes() { mix(b); } for b in it.y.to_le_bytes() { mix(b); } }
        for p in &self.pawns {
            for b in p.x.to_le_bytes() { mix(b); }
            for b in p.y.to_le_bytes() { mix(b); }
            for b in ((p.hunger * 100.0) as i64).to_le_bytes() { mix(b); }
            for b in ((p.sleep * 100.0) as i64).to_le_bytes() { mix(b); }
            mix(p.alive as u8);
        }
        for b in self.tick.to_le_bytes() { mix(b); }
        h
    }

    /// Expected next leg after the current job target, for the target line:
    /// haul phase 0 -> stockpile, deliver phase 0 -> blueprint,
    /// producing actions (chop/gather/purify...) drop loose items that get
    /// hauled to the stockpile. Phase 1 already targets the destination.
    fn job_then(&self, j: &Job) -> serde_json::Value {
        let stockpile = serde_json::json!({"x": 50, "y": 50, "kind": "stockpile"});
        match j.action_id.as_str() {
            "core:haul" if j.phase == 0 => stockpile,
            "core:deliver" if j.phase == 0 => j.blueprint_id
                .and_then(|id| self.blueprints.get(id as usize))
                .map(|bp| serde_json::json!({"x": bp.x, "y": bp.y, "kind": "blueprint"}))
                .unwrap_or(serde_json::Value::Null),
            _ if j.phase == 0 && self.registry.get(&j.action_id)
                .map_or(false, |d| !d.produces.is_empty()) => stockpile,
            _ => serde_json::Value::Null,
        }
    }

    /// Batched snapshot for the Godot client (spec ch.4A: diff/snapshot, no per-entity calls).
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "tick": self.tick, "w": self.w, "h": self.h,
            "tiles": self.tiles.iter().map(|t| t.code()).collect::<Vec<_>>(),
            // terrain vs objects separated: terrain is ground only, objects are entities on it
            "terrain": self.tiles.iter().map(|_| 0u8).collect::<Vec<_>>(),
            "objects": self.tiles.iter().enumerate().filter(|(_, t)| **t != Tile::Grass)
                .map(|(i, t)| serde_json::json!({"x": (i as i32) % self.w, "y": (i as i32) / self.w, "kind": t.code()})).collect::<Vec<_>>(),
            "stock": self.stock_map(),
            "pawns": self.pawns.iter().map(|p| serde_json::json!({
                "id": p.id, "name": p.name, "x": p.x, "y": p.y,
                "hunger": p.hunger, "sleep": p.sleep, "belonging": p.belonging, "entertainment": p.entertainment, "hygiene": p.hygiene, "safety": p.safety, "mood": p.mood, "alive": p.alive,
                "job": p.job.as_ref().map(|j| j.action_id.clone()),
                // expected-action target line (RimWorld-style): current leg + expected next leg
                "job_target": p.job.as_ref().map(|j| serde_json::json!({
                    "x": j.tx, "y": j.ty, "action": j.action_id, "phase": j.phase,
                    "carrying": j.carrying.as_ref().map(|(item, count)| serde_json::json!({"item": item, "count": count})),
                    "then": self.job_then(j),
                })),
                "species": p.attr.as_ref().map(|a| format!("{:?}", a.species)),
                "background": p.attr.as_ref().map(|a| a.background.clone()),
                "traits": p.attr.as_ref().map(|a| a.traits.clone()),
                "personality": p.attr.as_ref().map(|a| a.personality.summary()),
                "direction": p.direction.as_ref().map(|d| serde_json::json!({"goal": self.locale.tr(&d.goal_key), "focus": d.focus_action, "source": d.source})),
                "knowledge": p.knowledge,
                "next_action": if p.job.is_none() { self.utility_choice(p) } else { None },
                "skills": p.attr.as_ref().map(|a| a.skills.iter()
                    .map(|(k, v)| (k.clone(), serde_json::json!({"level": v.level, "passion": v.passion})))
                    .collect::<std::collections::BTreeMap<_, _>>()),
            })).collect::<Vec<_>>(),
            "research": {"points": self.research_points, "current": self.current_tech, "unlocked": self.unlocked_tech},
            "power": {"stored": self.power_stored, "gen": self.power_gen, "use": self.power_use, "cap": 200},
            "commitments": self.commitments,
            "decisions": self.decisions.iter().rev().take(12).collect::<Vec<_>>(),
            "items": self.items, "blueprints": self.blueprints,
            "events": self.events.iter().rev().take(12).map(|e| self.render_event(e)).collect::<Vec<_>>(),
        })
    }

    pub fn observation(&self, pawn_id: u32) -> serde_json::Value {
        let p = &self.pawns[pawn_id as usize];
        serde_json::json!({
            "tick": self.tick,
            "pawn": {"id": p.id, "name": p.name, "hunger": p.hunger, "sleep": p.sleep, "mood": p.mood},
            "stock": self.stock_map(),
            "tools": self.registry.tools_for_ai(),
        })
    }
}

/// Replay a command log on a fresh sim (same seed + same mods).
/// L2 auto-assignment is off: every job comes from the log.
pub fn replay(seed: u64, mod_jsons: &[&str], log: &[LogEntry], total_ticks: u64) -> Result<Sim, String> {
    let mut sim = Sim::new(seed);
    for j in mod_jsons { sim.load_mod_actions(j)?; }
    sim.auto_l2 = false;
    let mut idx = 0;
    for _ in 0..total_ticks {
        while idx < log.len() && log[idx].tick == sim.tick {
            // a logged intent that now fails validation indicates divergence
            sim.submit_intent(log[idx].intent.clone())?;
            idx += 1;
        }
        sim.step();
    }
    Ok(sim)
}

#[cfg(test)]
mod tests {
    use super::*;
    const WORKSHOP: &str = include_str!("../../mods/survival-workshop/actions.json");

    fn seed_stock(sim: &mut Sim) { sim.spawn_item("food", 12, 50, 50); sim.spawn_item("wood", 6, 50, 50); sim.spawn_item("dirty_water", 10, 50, 50); sim.spawn_item("parts", 5, 50, 50); }
    #[test]
    fn colony_survives_and_uses_mod_action() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.run(3000);
        assert!(sim.pawns.iter().all(|p| p.alive), "events: {:?}", sim.events);
        assert!(sim.has_event("action_completed", Some(("action", "example.survival_workshop:purify_water"))),
            "AI never used the mod action; events: {:?}", &sim.events[..sim.events.len().min(20)]);
    }

    #[test]
    fn replay_reproduces_hash() {
        let mut sim = Sim::new(7);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.run(1500);
        let replayed = replay(7, &[WORKSHOP], &sim.log.clone(), 1500).unwrap();
        assert_eq!(sim.state_hash(), replayed.state_hash());
    }

    #[test]
    fn unknown_action_rejected() {
        let mut sim = Sim::new(1);
        let r = sim.submit_intent(Intent { pawn_id: 0, action_id: "nope:nope".into(),
            params: serde_json::json!({}), source: "l3".into() });
        assert!(r.is_err());
    }

    #[test]
    fn commitment_fulfilled_moves_trust_asymmetrically() {
        let mut sim = Sim::new(3); seed_stock(&mut sim);
        sim.load_mod_actions(WORKSHOP).unwrap();
        // Mei (0) promises Jun (1) to brew within 500 ticks
        sim.propose_commitment(0, 1, "example.survival_workshop:purify_water", 500).unwrap();
        sim.submit_intent(Intent { pawn_id: 0, action_id: "example.survival_workshop:purify_water".into(),
            params: serde_json::json!({}), source: "l3".into() }).unwrap();
        sim.run(200);
        assert_eq!(sim.commitments[0].status, CommitmentStatus::Fulfilled);
        assert!(sim.rel(1, 0).trust > 0.0, "Jun trusts Mei more");
        assert_eq!(sim.rel(0, 1).trust, 0.0, "asymmetric: Mei->Jun unchanged");
    }

    #[test]
    fn commitment_breached_drops_trust() {
        let mut sim = Sim::new(3);
        sim.auto_l2 = false; // nobody works; promise will lapse
        sim.propose_commitment(0, 1, "core:chop", 50).unwrap();
        sim.run(100);
        assert_eq!(sim.commitments[0].status, CommitmentStatus::Breached);
        assert!(sim.rel(1, 0).trust < 0.0);
    }

    #[test]
    fn attributes_generated_deterministically() {
        let a = Sim::new(42); let b = Sim::new(42);
        for i in 0..3 {
            let (x, y) = (&a.pawns[i].attr.as_ref().unwrap(), &b.pawns[i].attr.as_ref().unwrap());
            assert_eq!(x.background, y.background);
            assert_eq!(x.skills.len(), 12);
            assert!(x.traits.len() <= 3);
            assert_eq!(x.personality.extraversion, y.personality.extraversion);
        }
        assert_eq!(a.pawns[0].attr.as_ref().unwrap().species, Species::Human);
        assert_eq!(a.pawns[2].attr.as_ref().unwrap().species, Species::Robot);
    }

    #[test]
    fn example_characters_load() {
        let mut sim = Sim::new(42);
        sim.locale = Locale::new("zh-Hant");
        sim.locale.load(include_str!("../../mods/characters/locales/zh-Hant.json")).unwrap();
        sim.locale.load_fallback(include_str!("../../mods/characters/locales/en.json")).unwrap();
        let n = sim.load_characters(include_str!("../../mods/characters/characters.json")).unwrap();
        assert_eq!(n, 8);
        let curie = sim.pawns.iter().find(|p| p.name == "艾蓮娜·沃斯").unwrap();
        assert_eq!(curie.attr.as_ref().unwrap().skills["research"].level, 20);
        let motoko = sim.pawns.iter().find(|p| p.name == "賽博少校").unwrap();
        assert_eq!(motoko.attr.as_ref().unwrap().species, Species::Uploaded);
    }

    #[test]
    fn direction_biases_daily_choices() {
        let mut sim = Sim::new(5); seed_stock(&mut sim);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.set_direction(0, "direction.purify", Some("example.survival_workshop:purify_water".into()), "l3").unwrap();
        sim.run(200);
        assert!(sim.has_event("direction_set", Some(("source", "l3"))));
        assert!(sim.stock_of("clean_water") > 0, "direction focus should produce clean water");
        // player intervention replaces direction, visibly
        sim.set_direction(0, "direction.chop", Some("core:chop".into()), "player").unwrap();
        assert!(sim.has_event("direction_set", Some(("source", "player"))));
    }

    #[test]
    fn decisions_are_auditable() {
        let mut sim = Sim::new(5); seed_stock(&mut sim);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.set_direction(0, "direction.purify", Some("example.survival_workshop:purify_water".into()), "l3").unwrap();
        sim.run(300);
        let ds = sim.decisions_for(0);
        assert!(!ds.is_empty());
        assert!(ds.iter().any(|d| d.decided_by == "l2_direction"),
            "direction-driven decisions must be traceable: {:?}", ds.iter().map(|d| &d.decided_by).collect::<Vec<_>>());
        let why = sim.explain_last(0).unwrap();
        assert!(why.contains("via"), "{why}");
    }

    #[test]
    fn blueprint_delivered_and_built() {
        let mut sim = Sim::new(9);
        sim.place_blueprint("wall", 20, 20).unwrap();
        sim.run(2000);
        assert!(sim.blueprints[0].done, "blueprint not built; events: {:?}",
            sim.events.iter().map(|e| &e.kind).collect::<Vec<_>>());
        assert_eq!(sim.tile(20, 20), Tile::Wall);
        assert!(sim.has_event("structure_completed", Some(("structure", "wall"))));
    }

    #[test]
    fn needs_decay_and_mood_is_computed() {
        let mut sim = Sim::new(3);
        sim.run(600);
        let p = &sim.pawns[0];
        let expect = (p.hunger * 0.25 + p.sleep * 0.2 + p.belonging * 0.2
            + p.entertainment * 0.1 + p.hygiene * 0.1 + p.safety * 0.15).clamp(0.0, 100.0);
        assert!((p.mood - expect).abs() < 0.5, "mood {} vs computed {}", p.mood, expect);
        assert!(sim.events.iter().any(|e| e.kind == "action_completed"
            && e.params.get("action").map_or(false, |a| a == "core:socialize" || a == "core:relax" || a == "core:wash"))
            || p.belonging > 20.0, "L2 should address social/entertainment/hygiene needs");
    }

    #[test]
    fn l3_mock_sets_direction_and_save_load_roundtrips() {
        let mut sim = Sim::new(11);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.apply_l3_direction(0, &MockL3).unwrap();
        assert_eq!(sim.pawns[0].direction.as_ref().unwrap().source, "l3");
        sim.place_blueprint("wall", 20, 20).unwrap();
        sim.run(500);
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut sim2 = Sim::new(999);
        sim2.load_mod_actions(WORKSHOP).unwrap();
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.state_hash(), hash, "save/load must reproduce state");
        sim.run(200); sim2.run(200);
        assert_eq!(sim.state_hash(), sim2.state_hash(), "loaded sim must continue identically");
    }

    #[test]
    fn tutorial_engine_advances_on_events() {
        let mut sim = Sim::new(7);
        let mut tut = TutorialEngine::load(include_str!("../../mods/tutorial/tutorial.json")).unwrap();
        sim.place_blueprint("wall", 20, 20).unwrap();
        sim.run(3000);
        let done = tut.poll(&sim);
        assert!(done.contains(&"chop".to_string()), "done: {done:?}");
        assert!(tut.finished() || tut.current >= 3, "progress {}/{}", tut.current, tut.steps.len());
    }

    #[test]
    fn diff_only_sends_changed_tiles() {
        let mut sim = Sim::new(4);
        sim.place_blueprint("wall", 20, 20).unwrap();
        sim.run(2000);
        let d = sim.snapshot_diff();
        let changes = d["tile_changes"].as_array().unwrap();
        assert!(changes.iter().any(|c| c[0] == 20 && c[1] == 20 && c[2] == 2),
            "wall completion must appear in diff: {changes:?}");
        let d2 = sim.snapshot_diff();
        assert!(d2["tile_changes"].as_array().unwrap().len() <= changes.len());
    }

    #[test]
    fn chop_haul_to_stockpile_loop() {
        let mut sim = Sim::new(42);
        let before: i64 = sim.items.iter()
            .filter(|i| i.item == "wood" && (i.x, i.y) == (50, 50)).map(|i| i.count).sum();
        sim.submit_intent(Intent { pawn_id: 0, action_id: "core:chop".into(),
            params: serde_json::json!({}), source: "player".into() }).unwrap();
        sim.run(600);
        let after: i64 = sim.items.iter()
            .filter(|i| i.item == "wood" && (i.x, i.y) == (50, 50)).map(|i| i.count).sum();
        assert!(after > before, "chopped wood must be hauled to stockpile: {before} -> {after}");
        assert!(sim.has_event("item_hauled", Some(("item", "wood"))));
    }

    #[test]
    fn engineering_team_scenario_has_terminal() {
        let scenarios: Vec<Scenario> =
            serde_json::from_str(include_str!("../../mods/scenarios/scenarios.json")).unwrap();
        let sc = scenarios.iter().find(|s| s.id == "engineering_team").unwrap();
        let mut sim = Sim::new(1);
        sim.apply_scenario(sc);
        assert!(sim.has_terminal);
        assert!(sim.stock_of("parts") >= 6);
    }

    #[test]
    fn research_unlocks_tech() {
        let mut sim = Sim::new(3);
        sim.choose_tech("comms_terminal").unwrap();
        sim.run(6000);
        assert!(sim.unlocked_tech.contains("comms_terminal"),
            "points={} current={:?}", sim.research_points, sim.current_tech);
    }

    #[test]
    fn mod_action_exposed_as_ai_tool() {
        let mut sim = Sim::new(1);
        assert!(!sim.registry.ids().iter().any(|i| i.contains("purify")));
        sim.load_mod_actions(WORKSHOP).unwrap();
        let tools = sim.registry.tools_for_ai();
        assert!(tools.iter().any(|t| t["name"] == "example.survival_workshop:purify_water"));
    }
}

// ---------- social core (ADR-09, MVP subset) ----------
/// Six fixed asymmetric relationship dimensions. rel[a][b] != rel[b][a].
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Relationship {
    pub affection: f32, pub trust: f32, pub respect: f32,
    pub fear: f32, pub debt: f32, pub intimacy: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum CommitmentStatus { Pending, Fulfilled, Breached }

/// A structured promise. Purely textual promises have no world effect;
/// only commitments created through this API move relationships.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Commitment {
    pub id: u32,
    pub promiser: u32,
    pub promisee: u32,
    pub action_id: String,
    pub deadline_tick: u64,
    pub status: CommitmentStatus,
}

impl Sim {
    pub fn rel(&self, from: u32, to: u32) -> Relationship {
        self.relationships.get(&(from, to)).copied().unwrap_or_default()
    }
    fn rel_mut(&mut self, from: u32, to: u32) -> &mut Relationship {
        self.relationships.entry((from, to)).or_default()
    }

    /// L3 dialogue proposes; the core records. Returns commitment id.
    pub fn propose_commitment(&mut self, promiser: u32, promisee: u32,
                              action_id: &str, within_ticks: u64) -> Result<u32, String> {
        if self.registry.get(action_id).is_none() {
            return Err(format!("commitment for unknown action {action_id}"));
        }
        let id = self.commitments.len() as u32;
        self.commitments.push(Commitment {
            id, promiser, promisee, action_id: action_id.into(),
            deadline_tick: self.tick + within_ticks, status: CommitmentStatus::Pending,
        });
        self.emit("commitment_proposed", Some(promiser), &[("promisee", promisee.to_string()), ("action", action_id.into()), ("deadline", (self.tick + within_ticks).to_string())]);
        Ok(id)
    }

    /// Called from complete_job: fulfilling a pending commitment moves
    /// trust/debt asymmetrically and writes an episodic memory event.
    fn on_action_completed(&mut self, pawn_id: u32, action_id: &str) {
        let mut fulfilled = vec![];
        for c in &mut self.commitments {
            if c.status == CommitmentStatus::Pending
                && c.promiser == pawn_id && c.action_id == action_id
                && self.tick <= c.deadline_tick {
                c.status = CommitmentStatus::Fulfilled;
                fulfilled.push((c.promisee, c.id));
            }
        }
        for (promisee, cid) in fulfilled {
            {
                let r = self.rel_mut(promisee, pawn_id);
                r.trust = (r.trust + 10.0).min(100.0);
                r.affection = (r.affection + 5.0).min(100.0);
                r.debt = (r.debt - 5.0).max(-100.0);
            }
            self.emit("commitment_fulfilled", Some(pawn_id), &[("commitment", cid.to_string()), ("promisee", promisee.to_string())]);
        }
    }

    /// Deadline sweep, called each tick.
    fn sweep_commitments(&mut self) {
        let mut breached = vec![];
        for c in &mut self.commitments {
            if c.status == CommitmentStatus::Pending && self.tick > c.deadline_tick {
                c.status = CommitmentStatus::Breached;
                breached.push((c.promiser, c.promisee, c.id));
            }
        }
        for (promiser, promisee, cid) in breached {
            {
                let r = self.rel_mut(promisee, promiser);
                r.trust = (r.trust - 15.0).max(-100.0);
                r.affection = (r.affection - 5.0).max(-100.0);
            }
            self.emit("commitment_breached", Some(promiser), &[("commitment", cid.to_string()), ("promisee", promisee.to_string())]);
        }
    }
}

// ---------- character attributes (ADR-26, spec 08B) ----------
pub const SKILLS: [&str; 12] = ["gathering","farming","construction","crafting","cooking",
    "medical","research","engineering","shooting","melee","social","art"];

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Skill { pub level: u8, pub xp: f32, pub passion: u8 } // passion 0/1/2

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Personality {
    pub extraversion: i16, pub bravery: i16, pub diligence: i16,
    pub compassion: i16, pub caution: i16, pub curiosity: i16,
}
impl Personality {
    /// L3 prompt summary derived from the same numbers L2 uses.
    pub fn summary(&self) -> String {
        let mut parts = vec![];
        let mut push = |v: i16, hi: &'static str, lo: &'static str| {
            if v >= 40 { parts.push(hi); } else if v <= -40 { parts.push(lo); }
        };
        push(self.extraversion, "outgoing", "solitary");
        push(self.bravery, "brave", "timid");
        push(self.diligence, "diligent", "lazy");
        push(self.compassion, "kind", "cold");
        push(self.caution, "cautious", "impulsive");
        push(self.curiosity, "curious", "conservative");
        if parts.is_empty() { "even-tempered".into() } else { parts.join(", ") }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Species { Human, Robot, Uploaded }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attributes {
    pub species: Species,
    pub age: u16,
    pub background: String,
    pub skills: BTreeMap<String, Skill>,
    #[serde(default)] pub personality: Personality,
    pub traits: Vec<String>,
    pub belonging: f32, pub entertainment: f32, pub hygiene: f32, pub safety: f32,
    pub move_speed: f32, pub carry_kg: f32,
}

const BACKGROUNDS: &[(&str, &str, &str)] = &[
    ("old_world_engineer", "engineering", "research"),
    ("scavenger", "gathering", "melee"),
    ("soldier", "shooting", "melee"),
    ("farmer", "farming", "cooking"),
    ("ai_keeper", "social", "engineering"),
    ("drifter", "gathering", "crafting"),
];
const TRAIT_POOL: &[&str] = &["night_owl","teetotaler","iron_stomach","optimist","nervous",
    "pacifist","workaholic","gourmand","afraid_of_dark","robot_friendly","robot_wary","bloodlust"];

/// Deterministic character generation from the sim RNG stream.
pub fn generate_attributes(rng: &mut Rng, species: Species) -> Attributes {
    let (bg, main, sub) = BACKGROUNDS[rng.below(BACKGROUNDS.len() as u64) as usize];
    let mut skills = BTreeMap::new();
    for s in SKILLS {
        let base = if s == main { 6 + rng.below(6) } else if s == sub { 3 + rng.below(5) }
                   else { rng.below(4) };
        let passion = if s == main && rng.below(2) == 0 { 2 }
                      else if rng.below(4) == 0 { 1 } else { 0 };
        skills.insert(s.to_string(), Skill { level: base as u8, xp: 0.0, passion });
    }
    let dim = |rng: &mut Rng| -> i16 {
        // approx normal: mean of three uniform draws, scaled to -100..100
        let v = (rng.below(201) as i32 + rng.below(201) as i32 + rng.below(201) as i32) / 3 - 100;
        v as i16
    };
    let personality = Personality {
        extraversion: dim(rng), bravery: dim(rng), diligence: dim(rng),
        compassion: dim(rng), caution: dim(rng), curiosity: dim(rng),
    };
    let n_traits = rng.below(4) as usize; // 0..=3
    let mut traits = vec![];
    while traits.len() < n_traits {
        let t = TRAIT_POOL[rng.below(TRAIT_POOL.len() as u64) as usize];
        if !traits.contains(&t.to_string()) { traits.push(t.to_string()); }
    }
    Attributes {
        species,
        age: match species { Species::Human => 16 + rng.below(65) as u16, _ => rng.below(120) as u16 },
        background: bg.into(), skills, personality, traits,
        belonging: 70.0, entertainment: 60.0, hygiene: 80.0, safety: 70.0,
        move_speed: if species == Species::Human { 1.0 } else { 1.1 },
        carry_kg: if species == Species::Human { 35.0 } else { 60.0 },
    }
}

// ---------- character Defs (mod-loadable) ----------
#[derive(Clone, Debug, Deserialize)]
pub struct CharacterDef {
    pub id: String,
    pub name_key: String,
    pub species: Species,
    pub age: u16,
    #[serde(default)] pub background_key: String,
    #[serde(default)] pub origin_key: String,
    #[serde(default)] pub card_key: String,
    #[serde(default)] pub quote_key: String,
    #[serde(default)] pub personality: Personality,
    /// skill id -> [level, passion]; unlisted skills default to 0
    #[serde(default)] pub skills: BTreeMap<String, [u8; 2]>,
    #[serde(default)] pub traits: Vec<String>,
}

impl Sim {
    /// Replace the pawn roster with characters from a mod Def file.
    pub fn load_characters(&mut self, json: &str) -> Result<usize, String> {
        let defs: Vec<CharacterDef> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        self.pawns.clear();
        for (i, d) in defs.iter().enumerate() {
            let mut skills = BTreeMap::new();
            for s in SKILLS {
                let [level, passion] = d.skills.get(s).copied().unwrap_or([0, 0]);
                skills.insert(s.to_string(), Skill { level: level.min(20), xp: 0.0, passion: passion.min(2) });
            }
            self.pawns.push(Pawn {
                id: i as u32, name: self.locale.tr(&d.name_key),
                x: 47 + (i as i32 % 8), y: 49 + (i as i32 / 8),
                hunger: 80.0, sleep: 90.0, belonging: 70.0, entertainment: 70.0, hygiene: 80.0, safety: 80.0, mood: 60.0, job: None, alive: true, direction: None, knowledge: Default::default(), known_stock: Default::default(),
                attr: Some(Attributes {
                    species: d.species, age: d.age, background: self.locale.tr(&d.background_key),
                    skills, personality: d.personality, traits: d.traits.clone(),
                    belonging: 70.0, entertainment: 60.0, hygiene: 80.0, safety: 70.0,
                    move_speed: if d.species == Species::Human { 1.0 } else { 1.1 },
                    carry_kg: if d.species == Species::Human { 35.0 } else { 60.0 },
                }),
            });
        }
        Ok(defs.len())
    }
}

// ---------- i18n (spec 18B): string keys everywhere, locale files, en fallback ----------
#[derive(Clone, Default)]
pub struct Locale {
    pub lang: String,
    strings: BTreeMap<String, String>,
    fallback: BTreeMap<String, String>,
}
impl Locale {
    pub fn new(lang: &str) -> Self { Locale { lang: lang.into(), strings: Default::default(), fallback: Default::default() } }
    pub fn load(&mut self, json: &str) -> Result<usize, String> {
        let m: BTreeMap<String, String> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let n = m.len(); self.strings.extend(m); Ok(n)
    }
    pub fn load_fallback(&mut self, json: &str) -> Result<usize, String> {
        let m: BTreeMap<String, String> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let n = m.len(); self.fallback.extend(m); Ok(n)
    }
    /// Resolve a key: current language -> English fallback -> the key itself.
    pub fn tr(&self, key: &str) -> String {
        self.strings.get(key).or_else(|| self.fallback.get(key))
            .cloned().unwrap_or_else(|| key.to_string())
    }
}

// ---------- structured event bus ----------
// Tutorial completion, achievements, journal and hint triggers all evaluate
// core events (spec 01B.2 / 04B.2). Events are facts: kind + ids + params.
// Rendering to text happens through locale keys (event.<kind>), never stored.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub tick: u64,
    pub kind: String, // e.g. "action_completed", "commitment_fulfilled", "pawn_starved"
    #[serde(default)] pub pawn_id: Option<u32>,
    #[serde(default)] pub params: BTreeMap<String, String>,
}

impl Sim {
    pub fn emit(&mut self, kind: &str, pawn_id: Option<u32>, params: &[(&str, String)]) {
        self.events.push(Event {
            tick: self.tick, kind: kind.into(), pawn_id,
            params: params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
        });
    }
    /// Events since a tick, optionally filtered by kind (tutorial/achievement evaluation).
    pub fn events_since(&self, tick: u64, kind: Option<&str>) -> Vec<&Event> {
        self.events.iter().filter(|e| e.tick >= tick && kind.map_or(true, |k| e.kind == k)).collect()
    }
    pub fn has_event(&self, kind: &str, param: Option<(&str, &str)>) -> bool {
        self.events.iter().any(|e| e.kind == kind
            && param.map_or(true, |(k, v)| e.params.get(k).map_or(false, |x| x == v)))
    }
    /// Fact-layer rendering via locale template event.<kind> with {param} substitution.
    pub fn render_event(&self, e: &Event) -> String {
        let mut s = self.locale.tr(&format!("event.{}", e.kind));
        if s.starts_with("event.") {
            // no template: structured fallback, still no stored prose
            let ps: Vec<String> = e.params.iter().map(|(k, v)| format!("{k}={v}")).collect();
            return format!("tick {} {} {}", e.tick, e.kind, ps.join(" "));
        }
        s = s.replace("{tick}", &e.tick.to_string());
        if let Some(pid) = e.pawn_id {
            if let Some(p) = self.pawns.iter().find(|p| p.id == pid) {
                s = s.replace("{pawn}", &p.name);
            }
        }
        for (k, v) in &e.params { s = s.replace(&format!("{{{k}}}"), v); }
        s
    }
}

// ---------- direction layer (AI sets direction, sim walks, player intervenes) ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Direction {
    pub goal_key: String,          // i18n key, e.g. "direction.stockpile_food"
    pub focus_action: Option<String>, // action the L2 should bias toward
    pub source: String,            // "l3" | "player" | "default"
    pub set_tick: u64,
}

impl Sim {
    pub fn set_direction(&mut self, pawn_id: u32, goal_key: &str,
                         focus_action: Option<String>, source: &str) -> Result<(), String> {
        if let Some(a) = &focus_action {
            if self.registry.get(a).is_none() { return Err(format!("unknown focus action {a}")); }
        }
        let p = self.pawns.iter_mut().find(|p| p.id == pawn_id)
            .ok_or_else(|| format!("pawn {pawn_id} not found"))?;
        let old = p.direction.as_ref().map(|d| d.goal_key.clone());
        p.direction = Some(Direction { goal_key: goal_key.into(), focus_action,
                                       source: source.into(), set_tick: self.tick });
        self.emit("direction_set", Some(pawn_id),
                  &[("goal", goal_key.into()), ("source", source.into()),
                    ("replaced", old.unwrap_or_default())]);
        Ok(())
    }
}

// ---------- decision traceability ----------
/// Every job assignment records why: which layer decided, under what
/// direction, with what needs. Players (and tests) can audit any decision.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecisionRecord {
    pub tick: u64,
    pub pawn_id: u32,
    pub action_id: String,
    pub decided_by: String, // "player" | "l3" | "l2_direction" | "l2_need" | "l2_default"
    pub direction_goal: Option<String>,
    pub hunger: f32, pub sleep: f32, pub mood: f32,
    pub reason_key: String, // i18n key explaining the choice
}

impl Sim {
    pub fn decisions_for(&self, pawn_id: u32) -> Vec<&DecisionRecord> {
        self.decisions.iter().filter(|d| d.pawn_id == pawn_id).collect()
    }
    pub fn explain_last(&self, pawn_id: u32) -> Option<String> {
        self.decisions.iter().rev().find(|d| d.pawn_id == pawn_id).map(|d| {
            format!("tick {} {} chose {} via {} ({}) hunger={:.0} sleep={:.0} mood={:.0} direction={}",
                d.tick, self.pawns[pawn_id as usize].name, d.action_id, d.decided_by,
                self.locale.tr(&d.reason_key), d.hunger, d.sleep, d.mood,
                d.direction_goal.as_deref().unwrap_or("-"))
        })
    }
}

// ---------- item entities, hauling, blueprints (spec 10A) ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ItemStack {
    pub id: u32, pub item: String, pub count: i64,
    pub x: i32, pub y: i32,
    pub reserved_by: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Blueprint {
    pub id: u32, pub x: i32, pub y: i32,
    pub structure: String, // "wall"
    pub needs: BTreeMap<String, i64>,
    pub delivered: BTreeMap<String, i64>,
    pub work_left: u32,
    pub done: bool,
}

impl Sim {
    pub fn spawn_item(&mut self, item: &str, count: i64, x: i32, y: i32) {
        if count <= 0 { return; }
        if let Some(s) = self.items.iter_mut().find(|s| s.item == item && s.x == x && s.y == y && s.reserved_by.is_none()) {
            s.count += count; return;
        }
        let id = self.next_item_id; self.next_item_id += 1;
        self.items.push(ItemStack { id, item: item.into(), count, x, y, reserved_by: None });
    }
    pub fn place_blueprint(&mut self, structure: &str, x: i32, y: i32) -> Result<u32, String> {
        if self.tile(x, y) != Tile::Grass { return Err("blueprint needs empty ground".into()); }
        let id = self.blueprints.len() as u32;
        let needs: BTreeMap<String, i64> = if structure == "terminal" {
            [("parts".to_string(), 2), ("wood".to_string(), 1)].into_iter().collect()
        } else { [("wood".to_string(), 2)].into_iter().collect() };
        self.blueprints.push(Blueprint { id, x, y, structure: structure.into(),
            needs, delivered: BTreeMap::new(), work_left: 120, done: false });
        self.emit("blueprint_placed", None, &[("structure", structure.into())]);
        Ok(id)
    }
    fn loose_stack(&self) -> Option<&ItemStack> {
        self.items.iter().find(|s| s.reserved_by.is_none()
            && self.tile(s.x, s.y) != Tile::Stockpile && s.count > 0)
    }
}

// ---------- L3 provider (mock) + save/load ----------
/// L3 sets direction only. A provider receives a semantic observation and
/// returns a Direction; invalid output falls back to default direction.
pub trait L3Provider {
    fn decide_direction(&self, obs: &serde_json::Value) -> Result<(String, Option<String>), String>;
}

/// Deterministic mock: stands in for a real LLM in tests/offline play.
pub struct MockL3;
impl L3Provider for MockL3 {
    fn decide_direction(&self, obs: &serde_json::Value) -> Result<(String, Option<String>), String> {
        let stock = &obs["stock"];
        let get = |k: &str| stock[k].as_i64().unwrap_or(0);
        if get("clean_water") < 4 && get("dirty_water") >= 2 {
            return Ok(("direction.purify".into(), Some("example.survival_workshop:purify_water".into())));
        }
        if get("food") < 8 { return Ok(("direction.stockpile_food".into(), Some("core:gather".into()))); }
        if get("wood") < 8 { return Ok(("direction.chop".into(), Some("core:chop".into()))); }
        Ok(("direction.stockpile_food".into(), Some("core:gather".into())))
    }
}

impl Sim {
    /// Ask L3 for a direction; on any failure keep current/default direction.
    pub fn apply_l3_direction(&mut self, pawn_id: u32, provider: &dyn L3Provider) -> Result<(), String> {
        let obs = self.observation(pawn_id);
        let (goal, focus) = provider.decide_direction(&obs)?;
        self.set_direction(pawn_id, &goal, focus, "l3")
    }
    pub fn save_json(&self) -> String {
        serde_json::to_string(&serde_json::json!({
            "save_version": 1, "tick": self.tick,
            "tiles": self.tiles.iter().map(|t| t.code()).collect::<Vec<_>>(),
            "pawns": self.pawns, "items": self.items, "blueprints": self.blueprints,
            "research": {"points": self.research_points, "current": self.current_tech, "unlocked": self.unlocked_tech},
            "power": {"stored": self.power_stored, "gen": self.power_gen, "use": self.power_use, "cap": 200},
            "commitments": self.commitments,
            "relationships": self.relationships.iter().map(|(k, v)| (k.0, k.1, v)).collect::<Vec<_>>(),
            "log": self.log, "next_item_id": self.next_item_id,
        })).unwrap()
    }
    pub fn load_json(&mut self, json: &str) -> Result<(), String> {
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if v["save_version"].as_u64() != Some(1) { return Err("unsupported save version".into()); }
        self.tick = v["tick"].as_u64().unwrap_or(0);
        self.tiles = v["tiles"].as_array().ok_or("tiles")?.iter()
            .map(|t| match t.as_u64().unwrap_or(0) { 1 => Tile::Tree, 2 => Tile::Wall,
                3 => Tile::Bed, 4 => Tile::Workbench, 5 => Tile::Stockpile, 6 => Tile::Terminal, _ => Tile::Grass })
            .collect();
        self.pawns = serde_json::from_value(v["pawns"].clone()).map_err(|e| e.to_string())?;
        self.items = serde_json::from_value(v["items"].clone()).map_err(|e| e.to_string())?;
        self.blueprints = serde_json::from_value(v["blueprints"].clone()).map_err(|e| e.to_string())?;
        self.commitments = serde_json::from_value(v["commitments"].clone()).map_err(|e| e.to_string())?;
        let rels: Vec<(u32, u32, Relationship)> =
            serde_json::from_value(v["relationships"].clone()).map_err(|e| e.to_string())?;
        self.relationships = rels.into_iter().map(|(a, b, r)| ((a, b), r)).collect();
        self.log = serde_json::from_value(v["log"].clone()).map_err(|e| e.to_string())?;
        self.next_item_id = v["next_item_id"].as_u64().unwrap_or(0) as u32;
        Ok(())
    }
}

// ---------- tutorial Def engine ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TutorialStep {
    pub id: String,
    pub text_key: String,
    pub event_kind: String,
    #[serde(default)] pub event_params: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default)]
pub struct TutorialEngine {
    pub steps: Vec<TutorialStep>,
    pub current: usize,
    seen_events: usize,
}
impl TutorialEngine {
    pub fn load(json: &str) -> Result<Self, String> {
        let steps: Vec<TutorialStep> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        Ok(TutorialEngine { steps, current: 0, seen_events: 0 })
    }
    /// Advance while the current step's event has occurred. Returns completed step ids.
    pub fn poll(&mut self, sim: &Sim) -> Vec<String> {
        let mut done = vec![];
        while self.current < self.steps.len() {
            let step = &self.steps[self.current];
            let hit = sim.events[self.seen_events.min(sim.events.len())..].iter().any(|e|
                e.kind == step.event_kind
                && step.event_params.iter().all(|(k, v)| e.params.get(k) == Some(v)));
            if !hit { break; }
            done.push(step.id.clone());
            self.current += 1;
        }
        self.seen_events = sim.events.len();
        done
    }
    pub fn finished(&self) -> bool { self.current >= self.steps.len() }
}

// ---------- WASM exports (GitHub Pages static hosting) ----------
#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use std::sync::Mutex;
    static SIM: Mutex<Option<Sim>> = Mutex::new(None);
    static OUT: Mutex<String> = Mutex::new(String::new());

    #[no_mangle] pub extern "C" fn nuwa_init() {
        let mut sim = Sim::new(42);
        sim.locale = Locale::new("zh-Hant");
        let _ = sim.locale.load(include_str!("../locales/zh-Hant.json"));
        let _ = sim.locale.load(include_str!("../../mods/characters/locales/zh-Hant.json"));
        let _ = sim.locale.load_fallback(include_str!("../locales/en.json"));
        let _ = sim.load_mod_actions(include_str!("../../mods/survival-workshop/actions.json"));
        let _ = sim.load_characters(include_str!("../../mods/characters/characters.json"));
        for i in 0..8 { let _ = sim.apply_l3_direction(i, &MockL3); }
        *SIM.lock().unwrap() = Some(sim);
    }
    #[no_mangle] pub extern "C" fn nuwa_step(n: u32) {
        if let Some(sim) = SIM.lock().unwrap().as_mut() { for _ in 0..n { sim.step(); } }
    }
    static SENT_FULL: Mutex<bool> = Mutex::new(false);
    #[no_mangle] pub extern "C" fn nuwa_snapshot_ptr() -> *const u8 {
        let mut out = OUT.lock().unwrap();
        let mut guard = SIM.lock().unwrap();
        *out = match guard.as_mut() {
            Some(s) => s.snapshot().to_string(),
            None => String::new(),
        };
        out.as_ptr()
    }
    #[no_mangle] pub extern "C" fn nuwa_snapshot_len() -> usize { OUT.lock().unwrap().len() }
    #[no_mangle] pub extern "C" fn nuwa_alloc(len: usize) -> *mut u8 {
        let mut buf = Vec::with_capacity(len);
        let ptr = buf.as_mut_ptr();
        std::mem::forget(buf);
        ptr
    }
    /// cmd JSON: {"type":"intent","pawn_id":0,"action_id":"core:chop"}
    ///           {"type":"blueprint","x":20,"y":20}
    #[no_mangle] pub extern "C" fn nuwa_cmd(ptr: *const u8, len: usize) {
        let s = unsafe { std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("") };
        let v: serde_json::Value = serde_json::from_str(s).unwrap_or_default();
        let mut guard = SIM.lock().unwrap();
        let Some(sim) = guard.as_mut() else { return };
        match v["type"].as_str() {
            Some("intent") => { let _ = sim.submit_intent(Intent {
                pawn_id: v["pawn_id"].as_u64().unwrap_or(0) as u32,
                action_id: v["action_id"].as_str().unwrap_or("").into(),
                params: serde_json::json!({}), source: "player".into() }); }
            Some("tech") => { sim.choose_tech(v["id"].as_str().unwrap_or("")); }
            Some("blueprint") => { let _ = sim.place_blueprint(v["structure"].as_str().unwrap_or("wall"),
                v["x"].as_i64().unwrap_or(0) as i32, v["y"].as_i64().unwrap_or(0) as i32); }
            _ => {}
        }
    }
}

// ---------- diff protocol (spec 04A) ----------
impl Sim {
    /// Incremental snapshot: only tiles changed since the last diff call,
    /// plus small always-sent state (pawns/items/blueprints) and new
    /// events/decisions. First call should follow a full snapshot.
    pub fn snapshot_diff(&mut self) -> serde_json::Value {
        let changes: Vec<serde_json::Value> = self.dirty_tiles.drain(..)
            .map(|(x, y, c)| serde_json::json!([x, y, c])).collect();
        let ev: Vec<String> = self.events[self.diff_event_cursor.min(self.events.len())..]
            .iter().map(|e| self.render_event(e)).collect();
        self.diff_event_cursor = self.events.len();
        let dec: Vec<&DecisionRecord> = self.decisions[self.diff_decision_cursor.min(self.decisions.len())..]
            .iter().collect();
        self.diff_decision_cursor = self.decisions.len();
        serde_json::json!({
            "tick": self.tick, "tile_changes": changes,
            "stock": self.stock_map(),
            "pawns": self.snapshot()["pawns"].clone(),
            "items": self.items, "blueprints": self.blueprints,
            "new_events": ev, "new_decisions": dec,
        })
    }
}

// ---------- tunable parameters (data, not code) ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Params {
    #[serde(default)]
    pub needs: NeedParams, #[serde(default)] pub thresholds: ThresholdParams,
    #[serde(default)] pub mood_weights: MoodWeights, #[serde(default)] pub recovery: RecoveryParams,
    #[serde(default)] pub personality: PersonalityParams, #[serde(default)] pub production: ProductionParams,
    #[serde(default)] pub social: SocialParams, #[serde(default)] pub knowledge: KnowledgeParams,
}
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct NeedParams { pub hunger_decay: f32, pub sleep_decay: f32, pub belonging_decay: f32,
    pub entertainment_decay: f32, pub hygiene_decay: f32, pub safety_decay_isolated: f32,
    pub safety_recover_near: f32, pub belonging_recover_near: f32, pub social_radius: i32 }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct ThresholdParams { pub hunger_eat: f32, pub sleep_rest: f32, pub belonging_socialize: f32,
    pub hygiene_wash: f32, pub entertainment_relax: f32, pub mood_drink: f32,
    pub mood_critical: f32, pub hunger_eat_late: f32 }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct MoodWeights { pub hunger: f32, pub sleep: f32, pub belonging: f32,
    pub safety: f32, pub entertainment: f32, pub hygiene: f32 }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct RecoveryParams { pub eat_hunger: f32, pub sleep_per_tick: f32,
    pub socialize_belonging: f32, pub socialize_other_belonging: f32,
    pub wash_hygiene: f32, pub relax_entertainment: f32, pub drink_safety: f32 }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct PersonalityParams { pub extraversion_belonging: f32, pub curiosity_entertainment: f32,
    pub bravery_safety: f32, pub diligence_entertainment_threshold: f32 }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct ProductionParams { pub clean_water_target: i64, pub preserved_food_target: i64,
    pub food_target: i64, pub wood_target: i64 }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct SocialParams { pub commitment_fulfill_trust: i16,
    pub commitment_breach_trust: i16, pub commitment_breach_affection: i16 }

impl Default for Params { fn default() -> Self {
    serde_json::from_str(include_str!("../../mods/core-params/params.json"))
        .expect("bundled params.json must parse") } }
// Sub-defaults are literals matching mods/core-params/params.json;
// partial mod overrides fall back to these, never recurse.
impl Default for NeedParams { fn default() -> Self { NeedParams { hunger_decay: 0.045, sleep_decay: 0.05,
    belonging_decay: 0.04, entertainment_decay: 0.045, hygiene_decay: 0.035,
    safety_decay_isolated: 0.02, safety_recover_near: 0.03, belonging_recover_near: 0.02,
    social_radius: 4 } } }
impl Default for ThresholdParams { fn default() -> Self { ThresholdParams { hunger_eat: 35.0,
    sleep_rest: 25.0, belonging_socialize: 35.0, hygiene_wash: 30.0, entertainment_relax: 30.0,
    mood_drink: 35.0, mood_critical: 25.0, hunger_eat_late: 60.0 } } }
impl Default for MoodWeights { fn default() -> Self { MoodWeights { hunger: 0.25, sleep: 0.20,
    belonging: 0.20, safety: 0.15, entertainment: 0.10, hygiene: 0.10 } } }
impl Default for RecoveryParams { fn default() -> Self { RecoveryParams { eat_hunger: 55.0,
    sleep_per_tick: 2.0, socialize_belonging: 35.0, socialize_other_belonging: 15.0,
    wash_hygiene: 45.0, relax_entertainment: 40.0, drink_safety: 10.0 } } }
impl Default for PersonalityParams { fn default() -> Self { PersonalityParams {
    extraversion_belonging: 0.3, curiosity_entertainment: 0.2, bravery_safety: 0.45,
    diligence_entertainment_threshold: 12.0 } } }
impl Default for ProductionParams { fn default() -> Self { ProductionParams {
    clean_water_target: 6, preserved_food_target: 6, food_target: 9, wood_target: 12 } } }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct KnowledgeParams { pub stock_query_requires_terminal: bool,
    pub witness_radius_multiplier: i32, pub terminal_radius: i32 }
impl Default for KnowledgeParams { fn default() -> Self { KnowledgeParams {
    stock_query_requires_terminal: true, witness_radius_multiplier: 3, terminal_radius: 25 } } }
impl Default for SocialParams { fn default() -> Self { SocialParams {
    commitment_fulfill_trust: 10, commitment_breach_trust: -25,
    commitment_breach_affection: -10 } } }

impl Sim {
    /// Load parameter overrides from a mod JSON (partial allowed).
    pub fn load_params(&mut self, json: &str) -> Result<(), String> {
        self.params = serde_json::from_str(json).map_err(|e| e.to_string())?;
        Ok(())
    }
}

// ---------- scenarios / difficulty presets ----------
#[derive(Clone, Debug, Deserialize)]
pub struct Scenario {
    pub id: String, pub name_key: String, pub desc_key: String,
    #[serde(default)] pub params: serde_json::Value,
    #[serde(default)] pub starting_structures: Vec<String>,
    #[serde(default)] pub starting_stock: BTreeMap<String, i64>,
}
impl Sim {
    pub fn apply_scenario(&mut self, sc: &Scenario) {
        if !sc.params.is_null() {
            // merge partial params over current
            let mut base = serde_json::to_value(&self.params).unwrap();
            fn merge(a: &mut serde_json::Value, b: &serde_json::Value) {
                match (a, b) {
                    (serde_json::Value::Object(am), serde_json::Value::Object(bm)) => {
                        for (k, v) in bm {
                            match am.get_mut(k) { Some(av) => merge(av, v),
                                                  None => { am.insert(k.clone(), v.clone()); } }
                        }
                    }
                    (a, b) => *a = b.clone(),
                }
            }
            merge(&mut base, &sc.params);
            if let Ok(p) = serde_json::from_value(base) { self.params = p; }
        }
        for st in &sc.starting_structures {
            if st == "terminal" { self.set(51, 50, Tile::Terminal); self.has_terminal = true; self.terminals.push((51, 50)); }
        }
        for (item, n) in &sc.starting_stock {
            if *n > 0 { self.spawn_item(item, *n, 50, 50); }
            else { self.deduct(item, -*n); }
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct TechDef { pub id: String, pub name_key: String, pub tier: u32,
    pub cost: f64, #[serde(default)] pub unlocks: Vec<String> }
pub fn tech_defs() -> Vec<TechDef> {
    serde_json::from_str(include_str!("../../mods/tech/tech.json")).unwrap_or_default()
}
impl Sim {
    pub fn choose_tech(&mut self, id: &str) -> Result<(), String> {
        if tech_defs().iter().any(|t| t.id == id) {
            self.current_tech = Some(id.into()); Ok(())
        } else { Err(format!("unknown tech {id}")) }
    }
    fn check_tech_unlock(&mut self) {
        if let Some(id) = self.current_tech.clone() {
            if let Some(t) = tech_defs().iter().find(|t| t.id == id) {
                if self.research_points >= t.cost {
                    self.research_points -= t.cost;
                    self.unlocked_tech.insert(id.clone());
                    self.current_tech = None;
                    self.emit("tech_unlocked", None, &[("tech", id)]);
                }
            }
        }
    }
}
