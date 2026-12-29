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

// ---------- world: three independent layers ----------
// A cell is terrain (ground) + optional object (entity on the ground) +
// optional zone (designated area). Wall and floor are separate layers:
// building a wall on a floor keeps the floor, demolishing the wall
// leaves the floor. Movement cost = terrain cost x object factor;
// blocking objects make the cell impassable regardless of terrain.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Terrain { Grass, Dirt, Floor, Road, Sand, ShallowWater, DeepWater }
impl Terrain {
    pub fn code(self) -> u8 { match self { Terrain::Grass=>0, Terrain::Dirt=>1,
        Terrain::Floor=>2, Terrain::Road=>3, Terrain::Sand=>4, Terrain::ShallowWater=>5,
        Terrain::DeepWater=>6 } }
    pub fn from_code(c: u64) -> Terrain { match c { 1=>Terrain::Dirt, 2=>Terrain::Floor,
        3=>Terrain::Road, 4=>Terrain::Sand, 5=>Terrain::ShallowWater,
        6=>Terrain::DeepWater, _=>Terrain::Grass } }
    /// Base move-cost multiplier (spec: distance/terrain; tunable via params).
    pub fn base_cost(self, p: &TerrainParams) -> f32 { match self {
        Terrain::Grass => p.grass, Terrain::Dirt => p.dirt, Terrain::Floor => p.floor,
        Terrain::Road => p.road, Terrain::Sand => p.sand,
        Terrain::ShallowWater => p.shallow_water,
        // deep water is impassable (move_cost_at returns None);
        // cost is infinite so no path ever prefers it
        Terrain::DeepWater => f32::INFINITY } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ObjKind { Tree, Wall, Bed, Workbench, Terminal, Door, Table, Chair, Lamp, Heater, WaterTank,
    ResearchBench, Stove, CraftingBench, BerryBush, Well }
impl ObjKind {
    /// Snapshot codes kept stable from the old single-tile scheme
    /// (5 was stockpile, now a zone; see ZoneKind).
    pub fn code(self) -> u8 { match self { ObjKind::Tree=>1, ObjKind::Wall=>2,
        ObjKind::Bed=>3, ObjKind::Workbench=>4, ObjKind::Terminal=>6,
        ObjKind::Door=>8, ObjKind::Table=>9, ObjKind::Chair=>10,
        ObjKind::Lamp=>11, ObjKind::Heater=>12, ObjKind::WaterTank=>13,
        ObjKind::ResearchBench=>14, ObjKind::Stove=>15, ObjKind::CraftingBench=>16,
        ObjKind::BerryBush=>17, ObjKind::Well=>18 } }
    pub fn from_code(c: u64) -> Option<ObjKind> { match c { 1=>Some(ObjKind::Tree),
        2=>Some(ObjKind::Wall), 3=>Some(ObjKind::Bed), 4=>Some(ObjKind::Workbench),
        6=>Some(ObjKind::Terminal), 8=>Some(ObjKind::Door), 9=>Some(ObjKind::Table),
        10=>Some(ObjKind::Chair), 11=>Some(ObjKind::Lamp), 12=>Some(ObjKind::Heater),
        13=>Some(ObjKind::WaterTank), 14=>Some(ObjKind::ResearchBench),
        15=>Some(ObjKind::Stove), 16=>Some(ObjKind::CraftingBench),
        17=>Some(ObjKind::BerryBush), 18=>Some(ObjKind::Well), _=>None } }
    /// Object move factor; None = impassable. Doors/chairs/lamps are
    /// passable furniture; tables/heaters/tanks block their cell.
    pub fn move_factor(self) -> Option<f32> { match self {
        ObjKind::Tree => Some(1.5), ObjKind::BerryBush => Some(1.2),
        ObjKind::Bed => Some(1.2),
        ObjKind::Door => Some(1.1), ObjKind::Chair | ObjKind::Lamp => Some(1.0),
        ObjKind::Wall | ObjKind::Workbench | ObjKind::Terminal
        | ObjKind::Table | ObjKind::Heater | ObjKind::WaterTank
        | ObjKind::ResearchBench | ObjKind::Stove
        | ObjKind::CraftingBench | ObjKind::Well => None } }
}

/// Work-station split (Hu 2026-12-29): research only at a research
/// bench, cooking/water at a stove, planks/tools/repair at a crafting
/// bench. The old workbench stays as the generic fallback station for
/// production (old saves with only a workbench keep producing), but it
/// no longer does research. Dedicated stations are preferred over the
/// generic workbench, and each station is exclusive (one pawn), so
/// building dedicated stations parallelises production.
pub fn station_kind(station: &str) -> Option<ObjKind> {
    match station {
        "tree" => Some(ObjKind::Tree), "berry_bush" => Some(ObjKind::BerryBush),
        "bed" => Some(ObjKind::Bed),
        "workbench" => Some(ObjKind::Workbench),
        "research_bench" => Some(ObjKind::ResearchBench),
        "stove" => Some(ObjKind::Stove),
        "crafting_bench" => Some(ObjKind::CraftingBench),
        "wall" => Some(ObjKind::Wall), "well" => Some(ObjKind::Well),
        _ => None,
    }
}
/// Can this object serve a job whose station is `station`?
pub fn station_matches(station: &str, kind: ObjKind) -> bool {
    station_kind(station) == Some(kind)
        // generic workbench fallback for production stations only
        || (kind == ObjKind::Workbench
            && matches!(station, "stove" | "crafting_bench"))
}
pub fn is_station_kind(kind: ObjKind) -> bool {
    matches!(kind, ObjKind::Workbench | ObjKind::ResearchBench
        | ObjKind::Stove | ObjKind::CraftingBench)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ZoneKind { Stockpile, Growing }
impl ZoneKind {
    pub fn code(self) -> u8 { match self { ZoneKind::Stockpile=>5, ZoneKind::Growing=>7 } }
    pub fn from_code(c: u64) -> Option<ZoneKind> { match c {
        5=>Some(ZoneKind::Stockpile), 7=>Some(ZoneKind::Growing), _=>None } }
    pub fn id(self) -> &'static str { match self {
        ZoneKind::Stockpile => "stockpile", ZoneKind::Growing => "growing" } }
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
    /// Work-group priorities (Work panel): 1 = first .. 4 = last,
    /// 0 = disabled. Direct player orders bypass priorities.
    #[serde(default = "default_work_priorities")]
    pub work_priorities: BTreeMap<String, u8>,
    /// Shift-queued player orders (RimWorld): executed in order when
    /// the current job finishes. Direct orders without Shift replace.
    #[serde(default)] pub job_queue: Vec<QueuedOrder>,
    /// 24h schedule (Schedule panel): sleep | work | recreation |
    /// anything, one entry per hour. Night owls get a shifted preset.
    #[serde(default = "default_schedule")]
    pub schedule: Vec<String>,
    /// Assigned bed cell (Assign panel); None = any free bed.
    #[serde(default)] pub bed: Option<(i32, i32)>,
    /// Outfit policy (Assign panel, simple): anything | work | warm |
    /// light. Stored preference; clothing items are not implemented
    /// yet, so this has no simulation effect yet (honest placeholder).
    #[serde(default = "default_policy")] pub outfit_policy: String,
    /// Diet policy (Assign panel): anything | fresh | preserved |
    /// vegetarian. Gates which edible items core:eat may consume.
    #[serde(default = "default_policy")] pub diet_policy: String,
    /// Allowed area rectangle (x1,y1,x2,y2) inclusive, Assign panel.
    /// Autonomous work targets outside it are not assigned; direct
    /// player orders (prioritize/goto) bypass it. None = everywhere.
    #[serde(default)] pub allowed_area: Option<(i32, i32, i32, i32)>,
    /// Most recent spoken line (AI or template) for the speech
    /// bubble; expires after params.ai.speech_ttl_ticks.
    #[serde(default)] pub last_speech: Option<Speech>,
    #[serde(default)] pub last_topic: String,
    #[serde(default)] pub last_chat_tick: u64,
    /// Relationship with the player-as-commander (dialogue system):
    /// requests/promises/direction through conversation move these;
    /// acceptance of future requests depends on them.
    #[serde(default)] pub player_affection: f32,
    #[serde(default)] pub player_trust: f32,
}

/// One spoken line. source: "ai" | "template".
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Speech {
    pub text: String, pub tick: u64, pub topic: String,
    pub source: String,
    #[serde(default)] pub listener_id: Option<u32>,
}

/// Social record entry (inspector / history). source: ai|template.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SocialLogEntry {
    pub tick: u64, pub pawn_id: u32,
    #[serde(default)] pub listener_id: Option<u32>,
    pub topic: String, pub text: String, pub source: String,
    #[serde(default)] pub model: String,
}
/// Player-as-commander dialogue (Hu 2026-12-29): the player talks
/// to a settler as a distant commander over comms. Core decides the
/// outcome (accept/refuse, commitment, direction, relationship);
/// L3 only words the reply when AI is enabled, template otherwise.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DialogueEntry {
    pub id: u32, pub tick: u64, pub pawn_id: u32,
    /// player | pawn
    pub role: String, pub text: String,
    /// player | template | ai
    pub source: String,
    #[serde(default)] pub accepted: Option<bool>,
    #[serde(default)] pub effect: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerCommitment {
    pub id: u32, pub pawn_id: u32, pub action_id: String,
    pub deadline_tick: u64, pub status: CommitmentStatus,
}
pub fn default_policy() -> String { "anything".into() }
pub const SCHEDULE_KINDS: &[&str] = &["sleep", "work", "recreation", "anything"];
pub fn default_schedule() -> Vec<String> { schedule_preset("default").unwrap() }
pub fn schedule_preset(name: &str) -> Option<Vec<String>> {
    let build = |sleep: &[usize], work: &[usize], rec: &[usize]| {
        let mut v = vec!["anything".to_string(); 24];
        for &h in sleep { v[h] = "sleep".into(); }
        for &h in work { v[h] = "work".into(); }
        for &h in rec { v[h] = "recreation".into(); }
        v
    };
    match name {
        // sleep 22-05, work 07-11 + 13-17, recreation at noon/evening
        "default" => Some(build(&[22,23,0,1,2,3,4,5],
            &[7,8,9,10,11,13,14,15,16,17], &[12,18,19,20,21])),
        // night owl: sleep 10-17, work through the night
        "night_owl" => Some(build(&[10,11,12,13,14,15,16,17],
            &[18,19,20,21,22,23,0,1,2], &[3,4,5,9])),
        "anything" => Some(vec!["anything".to_string(); 24]),
        _ => None,
    }
}

/// One Shift-queued player order. kind: goto | prioritize | intent.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueuedOrder {
    pub kind: String,
    #[serde(default)] pub action_id: String,
    pub x: i32, pub y: i32,
}

/// Work groups shown in the Work panel, in display order.
pub const WORK_GROUPS: &[&str] = &["construction", "hauling", "gathering",
    "production", "research", "social"];
pub fn default_work_priorities() -> BTreeMap<String, u8> {
    [("construction", 2), ("hauling", 2), ("gathering", 3),
     ("production", 3), ("research", 4), ("social", 4)]
        .iter().map(|(k, v)| (k.to_string(), *v)).collect()
}
/// Which work group an action belongs to (None = survival / direct order,
/// never gated by priorities).
pub fn action_work_group(action_id: &str) -> Option<&'static str> {
    Some(match action_id {
        "core:build_blueprint" | "core:deliver" | "core:build_wall"
        | "core:demolish" | "core:move_object" => "construction",
        "core:haul" => "hauling",
        "core:chop" | "core:gather" | "core:mine" | "core:fetch_water"
        | "core:sow" | "core:harvest" => "gathering",
        "core:bill" => "production",
        "core:research" => "research",
        "core:socialize" | "core:relax" => "social",
        _ if action_id.contains("purify_water")
            || action_id.contains("preserve_food")
            || action_id.contains("repair_machine") => "production",
        _ => return None,
    })
}
impl Pawn {
    /// 1..=4 priority, 0 = disabled (missing entry = default 3).
    pub fn work_priority(&self, group: &str) -> u8 {
        self.work_priorities.get(group).copied().unwrap_or(3).min(4)
    }
    pub fn skill_level(&self, skill: &str) -> u8 {
        self.attr.as_ref().and_then(|a| a.skills.get(skill))
            .map(|v| v.level).unwrap_or(0)
    }
    pub fn schedule_at(&self, hour: usize) -> &str {
        self.schedule.get(hour % 24).map(|s| s.as_str())
            .unwrap_or("anything")
    }
    pub fn in_allowed_area(&self, x: i32, y: i32) -> bool {
        match self.allowed_area {
            None => true,
            Some((x1, y1, x2, y2)) =>
                x >= x1.min(x2) && x <= x1.max(x2)
                && y >= y1.min(y2) && y <= y1.max(y2),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub action_id: String,
    pub tx: i32, pub ty: i32,
    pub work_left: u32,
    #[serde(default)] pub stack_id: Option<u32>,
    #[serde(default)] pub blueprint_id: Option<u32>,
    #[serde(default)] pub bill_id: Option<u32>,
    #[serde(default)] pub carrying: Option<(String, i64)>,
    /// Whole furniture being relocated (core:move_object), with its
    /// durability state preserved across the move.
    #[serde(default)] pub carrying_object: Option<String>,
    #[serde(default)] pub carrying_state: Option<ObjectState>,
    #[serde(default)] pub phase: u8,
    /// Fractional work accumulator: construction speed scales with the
    /// construction skill (0.5 + level*0.075 per tick), so progress is
    /// not limited to whole ticks.
    #[serde(default)] pub work_acc: f32,
}

/// Durability / remaining quantity of a world object (tree, structure).
/// Berry bushes: durability == remaining gather charges; gather
/// consumes one charge and depleted bushes regrow. Trees only yield
/// wood when chopped -- they are NOT a food source (Hu 2026-12-29).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ObjectState {
    pub durability: i32,
    pub max_durability: i32,
    pub quantity: i64,
    #[serde(default)] pub yield_item: Option<String>,
    #[serde(default)] pub yield_count: i64,
    #[serde(default)] pub regrow_at: Option<u64>,
    /// Building material (walls: wood | stone | metal; None = default).
    #[serde(default)] pub material: Option<String>,
}
impl ObjectState {
    fn for_kind(k: ObjKind, berry_charges: i32) -> Self {
        let (durability, quantity, yield_item, yield_count) = match k {
            ObjKind::Tree => (100, 1, Some("wood".to_string()), 3),
            ObjKind::BerryBush => (berry_charges, berry_charges as i64,
                Some("food".to_string()), 2),
            ObjKind::Wall => (100, 1, None, 0),
            ObjKind::Bed => (80, 1, None, 0),
            ObjKind::Workbench => (120, 1, None, 0),
            ObjKind::Terminal => (150, 1, None, 0),
            ObjKind::Door => (80, 1, None, 0),
            ObjKind::Table => (80, 1, None, 0),
            ObjKind::Chair => (50, 1, None, 0),
            ObjKind::Lamp => (40, 1, None, 0),
            ObjKind::Heater => (100, 1, None, 0),
            ObjKind::WaterTank => (100, 1, None, 0),
            ObjKind::ResearchBench => (100, 1, None, 0),
            ObjKind::Stove => (100, 1, None, 0),
            ObjKind::CraftingBench => (120, 1, None, 0),
            // well: groundwater source, infinite raw water per fetch
            ObjKind::Well => (150, 1, Some("raw_water".to_string()), 4),
        };
        ObjectState { durability, max_durability: durability, quantity,
            yield_item, yield_count, regrow_at: None,
            material: if k == ObjKind::Wall {
                Some("wood".into()) } else { None } }
    }
}

/// Wall materials (Hu 2026-12-29): same ObjKind::Wall, different
/// structure id / cost / durability / appearance. Legacy "wall" is
/// the wood wall. Durability mirrors RimWorld ratios (wood weakest).
pub fn wall_material(structure: &str) -> Option<&'static str> {
    match structure {
        "wall" | "wall_wood" => Some("wood"),
        "wall_stone" => Some("stone"),
        "wall_metal" => Some("metal"),
        _ => None,
    }
}
pub fn wall_durability(material: &str) -> i32 {
    match material { "stone" => 300, "metal" => 250, _ => 100 }
}

/// Mineral / scrap node: core-owned (was client-only decor), with
/// durability and remaining quantity. Mining action not yet implemented.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResourceNode {
    pub kind: String, // iron | gold | coal | scrap | wreck | parts
    pub x: f32, pub y: f32,
    pub durability: i32,
    pub max_durability: i32,
    pub quantity: i64,
    pub yield_item: String,
    pub yield_count: i64,
}

// ---------- agriculture: crop Defs + plants ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CropDef {
    pub id: String, pub name_key: String, pub grow_days: f32,
    pub yield_item: String, pub yield_count: i64,
    pub min_fertility: f32,
    #[serde(default)] pub seasons: Vec<String>,
}
pub fn crop_defs() -> Vec<CropDef> {
    serde_json::from_str(include_str!("../../mods/crops/crops.json"))
        .unwrap_or_default()
}
pub fn crop_def(id: &str) -> Option<CropDef> {
    crop_defs().into_iter().find(|c| c.id == id)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CropPlant {
    pub x: i32, pub y: i32, pub crop: String,
    /// 0 = just sown, 1 = mature / harvestable.
    pub growth: f32,
    #[serde(default)] pub sown_tick: u64,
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
        mk("core:research", "Research at a research bench to accumulate research points.", 40, "research_bench", &[], &[]),
        mk("core:sleep", "Sleep in a bed to restore rest.", 60, "bed", &[], &[]),
        mk("core:build_wall", "Build a wall segment from wood.", 25, "any", &[("wood", 2)], &[]),
        mk("core:demolish", "Demolish a wall or furniture; floor underneath remains, part of the material is refunded.", 25, "wall", &[], &[]),
        mk("core:gather", "Gather berries from a berry bush (trees yield no food).", 25, "berry_bush", &[], &[("food", 2)]),
        mk("core:mine", "Mine a designated resource node (stone/ore/scrap).", 40, "any", &[], &[]),
        mk("core:sow", "Sow the assigned crop in a growing zone cell.", 30, "any", &[], &[]),
        mk("core:harvest", "Harvest a mature crop in a growing zone.", 30, "any", &[], &[]),
        mk("core:socialize", "Spend time with another settler; restores belonging.", 20, "stockpile", &[], &[]),
        mk("core:wash", "Wash up with clean water; restores hygiene.", 15, "stockpile", &[("clean_water", 1)], &[]),
        mk("core:relax", "Rest and entertain yourself; restores entertainment.", 20, "stockpile", &[], &[]),
        mk("core:fetch_water", "Fetch raw water from a river bank or a well; hauled back, then purified at a stove.", 25, "water_source", &[], &[("raw_water", 4)]),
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
    pub terrain: Vec<Terrain>,
    pub objects: Vec<Option<ObjKind>>,
    pub zones: Vec<Option<ZoneKind>>,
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
    /// Pending demolish designations (Architect erase tool box-select).
    pub demolish_orders: Vec<(i32, i32)>,
    /// Colony-wide work designations (RimWorld Orders): published to
    /// everyone, idle pawns pick them up by Work-panel priority.
    /// Demolish designations live in demolish_orders (legacy storage),
    /// build designations are blueprints; both surface in the snapshot
    /// designation list alongside these.
    pub designations: Vec<Designation>,
    pub next_designation_id: u32,
    pub bills: Vec<Bill>,
    pub next_bill_id: u32,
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
    pub object_state: BTreeMap<String, ObjectState>,
    pub resources: Vec<ResourceNode>,
    /// Growing-zone crop assignment per cell ("x,y" -> crop id) and
    /// the plants themselves. Zone deletion keeps plants (they can
    /// still be harvested) but stops replanting.
    pub growing_crop: BTreeMap<String, String>,
    pub crops: Vec<CropPlant>,
    pub power_stored: f64,
    pub power_gen: f64,
    pub power_use: f64,
    /// L3 AI interface state. The core only queues requests and
    /// validates results; the host performs HTTP (web server thread
    /// or Pages browser fetch) so step() stays deterministic.
    pub ai_config: AiConfig,
    pub ai_requests: Vec<AiRequest>,
    pub ai_audit: Vec<AiAudit>,
    pub next_ai_request_id: u32,
    pub ai_last_trigger: BTreeMap<String, u64>,
    pub social_log: Vec<SocialLogEntry>,
    pub player_dialogue: Vec<DialogueEntry>,
    pub player_commitments: Vec<PlayerCommitment>,
    pub next_dialogue_id: u32,
}

impl Sim {
    pub fn new(seed: u64) -> Self {
        let (w, h) = (100, 100);
        let mut rng = Rng::new(seed);
        let mut terrain = vec![Terrain::Grass; (w * h) as usize];
        // terrain variety from a separate stream: tree/pawn generation
        // streams stay byte-identical to before the layer refactor.
        {
            let mut tr = Rng::new(seed ^ 0x7E44_A1A5);
            let blob = |terrain: &mut Vec<Terrain>, tr: &mut Rng, kind: Terrain, n: usize| {
                for _ in 0..n {
                    let (mut x, mut y) = (tr.below(w as u64) as i32, tr.below(h as u64) as i32);
                    for _ in 0..(6 + tr.below(14)) {
                        if (x - 50).abs() + (y - 50).abs() > 6 {
                            terrain[(y * w + x) as usize] = kind;
                        }
                        x = (x + tr.below(3) as i32 - 1).clamp(0, w - 1);
                        y = (y + tr.below(3) as i32 - 1).clamp(0, h - 1);
                    }
                }
            };
            blob(&mut terrain, &mut tr, Terrain::Dirt, 26);
            blob(&mut terrain, &mut tr, Terrain::Sand, 7);
            blob(&mut terrain, &mut tr, Terrain::ShallowWater, 6);
        }
        // River (Hu 2026-12-29): a meandering north-south band west
        // of camp -- deep centre (impassable), shallow banks
        // (wadeable, fetchable), sand shore. Centre stays x 36..40
        // so the east bank is always ~8-12 tiles from the stockpile
        // (50,50) and never floods camp, beds, stations or the
        // guaranteed stone/berry ring. Shallow FORDS break the deep
        // centre every ~16 rows (plus one by camp) so the river is
        // crossable and never splits the map -- shallow banks alone
        // do not connect across a continuous deep band.
        {
            let phase = (seed % 628) as f32 / 100.0;
            for y in 0..h {
                let cx = 38 + (2.5 * ((y as f32) * 0.11 + phase).sin())
                    .round() as i32;
                let ford = (48..=50).contains(&y)
                    || (y + (seed % 16) as i32) % 16 < 2;
                for (dx, kind) in [(-2, Terrain::Sand), (-1, Terrain::ShallowWater),
                                   (0, if ford { Terrain::ShallowWater }
                                       else { Terrain::DeepWater }),
                                   (1, Terrain::ShallowWater), (2, Terrain::Sand)] {
                    let x = cx + dx;
                    if x >= 0 && x < w {
                        terrain[(y * w + x) as usize] = kind;
                    }
                }
            }
        }
        let mut objects = vec![None; (w * h) as usize];
        for _ in 0..880 {
            let x = rng.below(w as u64) as i32;
            let y = rng.below(h as u64) as i32;
            objects[(y * w + x) as usize] = Some(ObjKind::Tree);
        }
        // Berry bushes are the only wild-food source (trees = wood
        // only). Separate stream so pawn generation is unchanged.
        // ~220 attempts on empty cells plus a guaranteed ring near
        // camp so the opening food chain cannot starve.
        {
            let mut br = Rng::new(seed ^ 0xBE44_1E55);
            for _ in 0..220 {
                let x = br.below(w as u64) as i32;
                let y = br.below(h as u64) as i32;
                if (x - 50).abs() + (y - 50).abs() <= 4 { continue; }
                let i = (y * w + x) as usize;
                if objects[i].is_none() {
                    objects[i] = Some(ObjKind::BerryBush);
                }
            }
            for (x, y) in [(46,46),(54,46),(46,54),(54,54),
                           (44,50),(56,50),(50,44),(50,56)] {
                objects[(y * w + x) as usize] = Some(ObjKind::BerryBush);
            }
        }
        // nothing stands in water: clear trees/bushes the random
        // scatter dropped into the river or ponds
        for i in 0..(w * h) as usize {
            if matches!(terrain[i],
                        Terrain::ShallowWater | Terrain::DeepWater) {
                objects[i] = None;
            }
        }
        let zones = vec![None; (w * h) as usize];
        let mut sim = Sim {
            w, h, terrain, objects, zones, pawns: vec![], stock: BTreeMap::new(),
            registry: ActionRegistry::new(), tick: 1050, rng, log: vec![], events: vec![], auto_l2: true, relationships: Default::default(), commitments: vec![], locale: Locale::new("en"), decisions: vec![], items: vec![], blueprints: vec![], demolish_orders: vec![], designations: vec![], next_designation_id: 0, bills: vec![], next_bill_id: 0, next_item_id: 0, dirty_tiles: vec![], diff_event_cursor: 0, diff_decision_cursor: 0, params: Params::default(), has_terminal: false, terminals: vec![], research_points: 0.0, current_tech: None, unlocked_tech: Default::default(), object_state: Default::default(), resources: vec![], growing_crop: Default::default(), crops: vec![], power_stored: 50.0, power_gen: 0.0, power_use: 0.0, ai_config: AiConfig::default(), ai_requests: vec![], ai_audit: vec![], next_ai_request_id: 0, ai_last_trigger: Default::default(), social_log: vec![], player_dialogue: vec![], player_commitments: vec![], next_dialogue_id: 0,
        };
        for a in core_actions() { sim.registry.register(a).unwrap(); }
        // starting camp: stockpile zone, beds, split work stations
        // (crafting bench + stove + research bench; the generic
        // workbench is buildable but no longer the starting bottleneck),
        // floor underneath (terrain: survives the furniture above it).
        for (x, y) in [(50, 50), (48, 48), (49, 48), (50, 48),
                       (51, 50), (52, 50), (52, 48)] {
            sim.set_terrain(x, y, Terrain::Floor);
        }
        sim.set_zone(50, 50, Some(ZoneKind::Stockpile));
        sim.set_object(48, 48, Some(ObjKind::Bed));
        sim.set_object(49, 48, Some(ObjKind::Bed));
        sim.set_object(50, 48, Some(ObjKind::Bed));
        sim.set_object(51, 50, Some(ObjKind::Stove));
        sim.set_object(52, 50, Some(ObjKind::CraftingBench));
        sim.set_object(52, 48, Some(ObjKind::ResearchBench));
        // starting tool kit (equipment, not consumable resources):
        // production bills check for these; missing tool = cannot start.
        sim.spawn_item("saw", 1, 50, 50);
        sim.spawn_item("pot", 1, 50, 50);
        sim.spawn_item("wrench", 1, 50, 50);
        // object durability/quantity for every object (trees incl.)
        for y in 0..h { for x in 0..w {
            if let Some(k) = sim.object_at(x, y) {
                let st = ObjectState::for_kind(k, sim.params.objects.berry_charges);
                sim.object_state.insert(format!("{x},{y}"), st);
            }
        }}
        // Mineral/scrap/stone nodes (deterministic; separate stream).
        // Stone is weighted heavily and four stone nodes are
        // guaranteed near camp: Hu could not find any stone source
        // (the client also lacked a stone sprite -- fixed there).
        // Nodes sit on integer cells with the object layer cleared,
        // so they are visible and clickable, never hidden under a tree.
        {
            let mut rr = Rng::new(seed ^ 0x51AB_C0DE);
            // (kind, yield_item, count, yield per mine)
            let plan: [(&str, &str, usize, i64); 7] = [
                ("stone", "stone", 24, 2), ("iron", "iron_ore", 12, 1),
                ("gold", "gold_ore", 6, 1), ("coal", "coal", 10, 1),
                ("scrap", "scrap_metal", 12, 1), ("wreck", "parts", 8, 1),
                ("parts", "parts", 8, 1)];
            let mut used: std::collections::BTreeSet<(i32, i32)> =
                Default::default();
            let place = |sim: &mut Sim, kind: &str, yield_item: &str,
                             yield_count: i64, x: i32, y: i32,
                             used: &mut std::collections::BTreeSet<(i32, i32)>| {
                if !used.insert((x, y)) { return; }
                sim.set_object(x, y, None); // visible, not under a tree
                let quantity = if kind == "stone" {
                    sim.params.objects.stone_node_quantity
                } else { sim.params.objects.mineral_quantity };
                sim.resources.push(ResourceNode {
                    kind: kind.into(), x: x as f32 + 0.5, y: y as f32 + 0.5,
                    durability: (quantity as i32) * 20,
                    max_durability: (quantity as i32) * 20,
                    quantity, yield_item: yield_item.into(), yield_count,
                });
            };
            for (x, y) in [(42,42),(58,42),(42,58),(58,58)] {
                place(&mut sim, "stone", "stone", 2, x, y, &mut used);
            }
            for (kind, yield_item, count, yield_count) in plan {
                let want = if kind == "stone" { count - 4 } else { count };
                let mut placed = 0;
                let mut guard = 0;
                while placed < want && guard < 4000 {
                    guard += 1;
                    let x = 3 + rr.below(94) as i32;
                    let y = 3 + rr.below(94) as i32;
                    if (x - 50).abs() + (y - 50).abs() <= 5 { continue; }
                    if matches!(sim.terrain_at(x, y),
                        Terrain::ShallowWater | Terrain::DeepWater) {
                        continue;
                    }
                    if used.contains(&(x, y)) { continue; }
                    place(&mut sim, kind, yield_item, yield_count,
                          x, y, &mut used);
                    placed += 1;
                }
            }
        }
        for (i, name) in ["Mei", "Jun", "Ada"].iter().enumerate() {
            sim.pawns.push(Pawn {
                id: i as u32, name: name.to_string(),
                x: 49 + i as i32, y: 49, hunger: 80.0, sleep: 90.0, belonging: 70.0, entertainment: 70.0, hygiene: 80.0, safety: 80.0, mood: 60.0,
                job: None, alive: true, attr: None, direction: None, knowledge: Default::default(), known_stock: Default::default(),
                work_priorities: default_work_priorities(), job_queue: vec![], schedule: default_schedule(), bed: None, outfit_policy: default_policy(), diet_policy: default_policy(), allowed_area: None, last_speech: None, last_topic: String::new(), last_chat_tick: 0, player_affection: 0.0, player_trust: 0.0,
            });
        }
        let species = [Species::Human, Species::Uploaded, Species::Robot];
        for i in 0..sim.pawns.len() {
            let a = generate_attributes(&mut sim.rng, species[i % 3]);
            if a.traits.iter().any(|t| t == "night_owl") {
                sim.pawns[i].schedule = schedule_preset("night_owl").unwrap();
            }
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
    fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h }
    pub fn terrain_at(&self, x: i32, y: i32) -> Terrain {
        if self.in_bounds(x, y) { self.terrain[self.idx(x, y)] } else { Terrain::Grass } }
    pub fn object_at(&self, x: i32, y: i32) -> Option<ObjKind> {
        // out of bounds reads as a wall: impassable, unbuildable
        if self.in_bounds(x, y) { self.objects[self.idx(x, y)] } else { Some(ObjKind::Wall) } }
    pub fn zone_at(&self, x: i32, y: i32) -> Option<ZoneKind> {
        if self.in_bounds(x, y) { self.zones[self.idx(x, y)] } else { None } }
    /// Movement cost of a cell: terrain cost x object factor.
    /// None = impassable (blocking object or out of bounds).
    pub fn move_cost_at(&self, x: i32, y: i32) -> Option<f32> {
        if !self.in_bounds(x, y) { return None; }
        if self.terrain_at(x, y) == Terrain::DeepWater { return None; }
        let base = self.terrain_at(x, y).base_cost(&self.params.terrain);
        match self.object_at(x, y) {
            None => Some(base),
            Some(k) => k.move_factor().map(|f| base * f),
        }
    }
    pub fn walkable_at(&self, x: i32, y: i32) -> bool { self.move_cost_at(x, y).is_some() }
    /// Nearest walkable cell to (x, y) excluding the cell itself
    /// (BFS rings, deterministic). Used to push pawns out of a cell a
    /// blocking object is about to occupy.
    fn nearest_walkable(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let mut seen = std::collections::BTreeSet::from([(x, y)]);
        let mut frontier = vec![(x, y)];
        while !frontier.is_empty() {
            let mut next = vec![];
            for (cx, cy) in frontier {
                for (dx, dy) in [(1,0),(-1,0),(0,1),(0,-1)] {
                    let (nx, ny) = (cx + dx, cy + dy);
                    if !self.in_bounds(nx, ny) || !seen.insert((nx, ny)) {
                        continue;
                    }
                    if self.walkable_at(nx, ny) { return Some((nx, ny)); }
                    next.push((nx, ny));
                }
            }
            frontier = next;
        }
        None
    }
    /// Legacy single-code view of a cell (object > zone > grass), kept
    /// for the diff protocol / older clients. New code uses the layers.
    fn legacy_code(&self, x: i32, y: i32) -> u8 {
        if let Some(k) = self.object_at(x, y) { return k.code(); }
        if let Some(z) = self.zone_at(x, y) { return z.code(); }
        0
    }
    fn mark_dirty(&mut self, x: i32, y: i32) {
        let c = self.legacy_code(x, y);
        self.dirty_tiles.push((x, y, c));
    }
    pub fn set_terrain(&mut self, x: i32, y: i32, t: Terrain) {
        if !self.in_bounds(x, y) { return; }
        let i = self.idx(x, y);
        if self.terrain[i] != t { self.terrain[i] = t; self.mark_dirty(x, y); }
    }
    pub fn set_object(&mut self, x: i32, y: i32, k: Option<ObjKind>) {
        if !self.in_bounds(x, y) { return; }
        let i = self.idx(x, y);
        if self.objects[i] != k {
            // Collision: a blocking object (wall/furniture) must never
            // materialise on a pawn -- that trapped the pawn inside the
            // wall, and it then walked out *through* it (Hu: walls can
            // be crossed). Push occupants to the nearest walkable cell
            // first (BFS, deterministic order).
            if k.map_or(false, |kind| kind.move_factor().is_none()) {
                let occupants: Vec<usize> = self.pawns.iter().enumerate()
                    .filter(|(_, p)| p.alive && p.x == x && p.y == y)
                    .map(|(i, _)| i).collect();
                for pi in occupants {
                    if let Some((nx, ny)) = self.nearest_walkable(x, y) {
                        self.pawns[pi].x = nx; self.pawns[pi].y = ny;
                    }
                }
            }
            self.objects[i] = k;
            match k {
                Some(kind) => { let st = ObjectState::for_kind(kind,
                    self.params.objects.berry_charges);
                    self.object_state.insert(format!("{x},{y}"), st); }
                None => { self.object_state.remove(&format!("{x},{y}")); }
            }
            self.mark_dirty(x, y);
        }
    }
    /// Place a wall of a material: durability + material recorded in
    /// ObjectState (snapshot material drives client appearance).
    pub fn set_wall(&mut self, x: i32, y: i32, material: &str) {
        self.set_object(x, y, Some(ObjKind::Wall));
        if let Some(st) = self.object_state.get_mut(&format!("{x},{y}")) {
            st.material = Some(material.to_string());
            st.durability = wall_durability(material);
            st.max_durability = wall_durability(material);
        }
    }
    pub fn set_zone(&mut self, x: i32, y: i32, z: Option<ZoneKind>) {
        if z == Some(ZoneKind::Growing) {
            self.growing_crop.entry(format!("{x},{y}"))
                .or_insert_with(|| "potato".into());
        }
        if !self.in_bounds(x, y) { return; }
        let i = self.idx(x, y);
        if self.zones[i] != z { self.zones[i] = z; self.mark_dirty(x, y); }
    }
    pub fn has_stockpile(&self) -> bool {
        self.zones.iter().any(|z| *z == Some(ZoneKind::Stockpile))
    }
    /// Nearest stockpile cell (Manhattan, scan order breaks ties --
    /// deterministic). Hauling targets this, never a hardcoded cell.
    pub fn nearest_stockpile(&self, from: (i32, i32)) -> Option<(i32, i32)> {
        let mut best: Option<(i32, i32, i32)> = None;
        for y in 0..self.h { for x in 0..self.w {
            if self.zone_at(x, y) == Some(ZoneKind::Stockpile) {
                let d = (x - from.0).abs() + (y - from.1).abs();
                if best.map_or(true, |(_, _, bd)| d < bd) { best = Some((x, y, d)); }
            }
        }}
        best.map(|(x, y, _)| (x, y))
    }
    /// Alert shown when hauling has nowhere to go.
    pub fn zone_alerts(&self) -> serde_json::Value {
        if self.has_stockpile() { return serde_json::json!([]); }
        let loose: i64 = self.items.iter()
            .filter(|s| self.zone_at(s.x, s.y) != Some(ZoneKind::Stockpile))
            .map(|s| s.count).sum();
        serde_json::json!([{ "kind": "no_stockpile", "loose_items": loose }])
    }
    /// Delete the connected same-kind zone containing (x, y) (the whole
    /// stockpile / growing area the player clicked). Items on those
    /// cells stay exactly where they are as ground items; haul jobs
    /// retarget to another stockpile, or pause (carried items dropped
    /// in place) when none remains. Returns cells removed.
    pub fn delete_zone(&mut self, x: i32, y: i32) -> Result<usize, String> {
        let kind = self.zone_at(x, y)
            .ok_or_else(|| format!("no zone at {x},{y}"))?;
        let mut cells = vec![]; let mut seen = std::collections::BTreeSet::new();
        let mut stack = vec![(x, y)];
        while let Some((cx, cy)) = stack.pop() {
            if !seen.insert((cx, cy)) || self.zone_at(cx, cy) != Some(kind) {
                continue;
            }
            cells.push((cx, cy, kind));
            for (dx, dy) in [(1,0),(-1,0),(0,1),(0,-1)] {
                stack.push((cx + dx, cy + dy));
            }
        }
        Ok(self.delete_zone_cells(cells))
    }
    /// Erase every zone cell inside a rectangle (Architect delete tool
    /// box-select). Partially erasing a zone is allowed. Returns the
    /// number of cells removed (0 = nothing there, not an error).
    pub fn delete_zone_rect(&mut self, x1: i32, y1: i32, x2: i32, y2: i32)
        -> usize {
        let (xa, xb) = (x1.min(x2).max(0), x1.max(x2).min(self.w - 1));
        let (ya, yb) = (y1.min(y2).max(0), y1.max(y2).min(self.h - 1));
        let mut cells = vec![];
        for y in ya..=yb { for x in xa..=xb {
            if let Some(kind) = self.zone_at(x, y) { cells.push((x, y, kind)); }
        }}
        self.delete_zone_cells(cells)
    }
    fn delete_zone_cells(&mut self, cells: Vec<(i32, i32, ZoneKind)>) -> usize {
        for (x, y, kind) in &cells {
            if *kind == ZoneKind::Growing {
                self.growing_crop.remove(&format!("{x},{y}"));
            }
        }
        if cells.is_empty() { return 0; }
        let n = cells.len();
        let mut by_kind: BTreeMap<&'static str, usize> = BTreeMap::new();
        for (x, y, kind) in &cells {
            self.set_zone(*x, *y, None);
            *by_kind.entry(kind.id()).or_insert(0) += 1;
        }
        // Items are untouched: they simply become ground items. Haul
        // jobs already carrying toward a deleted stockpile retarget to
        // the nearest remaining one; with none left they pause here
        // (carried stack dropped at the pawn, reservation released),
        // and assign_logistics stops dispatching new haul jobs.
        for pi in 0..self.pawns.len() {
            let is_haul = self.pawns[pi].job.as_ref()
                .map_or(false, |j| j.action_id == "core:haul");
            if !is_haul { continue; }
            if self.has_stockpile() {
                let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
                let retarget = {
                    let j = self.pawns[pi].job.as_ref().unwrap();
                    if j.phase == 1
                        && self.zone_at(j.tx, j.ty)
                            != Some(ZoneKind::Stockpile) {
                        self.nearest_stockpile((px, py))
                    } else { None }
                };
                if let Some((tx, ty)) = retarget {
                    let j = self.pawns[pi].job.as_mut().unwrap();
                    j.tx = tx; j.ty = ty;
                }
            } else {
                self.release_job_holds(pi);
                self.pawns[pi].job = None;
            }
        }
        for (kind, count) in by_kind {
            self.emit("zone_deleted", None,
                      &[("structure", kind.into()),
                        ("count", count.to_string())]);
        }
        n
    }
    pub fn object_state_at(&self, x: i32, y: i32) -> Option<&ObjectState> {
        self.object_state.get(&format!("{x},{y}"))
    }
    /// Generic reservation (RimWorld-style): an exclusive job target --
    /// tree/bed/workbench/wall station, blueprint construction/delivery,
    /// wall building -- is claimed by at most one pawn. Others must pick
    /// a different target instead of piling onto the same cell.
    fn job_is_exclusive(&self, j: &Job) -> bool {
        matches!(j.action_id.as_str(),
            "core:gather" | "core:chop" | "core:mine" | "core:sow" | "core:harvest"
            | "core:fetch_water"
            | "core:sleep" | "core:demolish"
            | "core:build_wall" | "core:build_blueprint" | "core:deliver" | "core:bill"
            | "core:move_object")
        || self.registry.get(&j.action_id)
            .map_or(false, |d| matches!(d.station.as_str(),
                "tree" | "berry_bush" | "bed" | "workbench" | "research_bench"
                | "stove" | "crafting_bench" | "wall" | "water_source" | "well"))
    }
    fn target_claimed(&self, x: i32, y: i32, pawn_id: u32) -> bool {
        self.pawns.iter().any(|q| q.alive && q.id != pawn_id
            && q.job.as_ref().map_or(false, |j|
                j.tx == x && j.ty == y && self.job_is_exclusive(j)))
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

    /// A fetchable water source cell: a well (groundwater), or a
    /// shallow/deep water cell with a walkable bank cell beside it
    /// (the pawn stands on the bank, never in deep water).
    pub fn is_water_source(&self, x: i32, y: i32) -> bool {
        if !self.in_bounds(x, y) { return false; }
        if self.object_at(x, y) == Some(ObjKind::Well) { return true; }
        matches!(self.terrain_at(x, y),
                 Terrain::ShallowWater | Terrain::DeepWater)
            && [(1,0),(-1,0),(0,1),(0,-1)].iter().any(|(dx, dy)|
                self.walkable_at(x + dx, y + dy))
    }
    /// Nearest unclaimed water source (river bank or well -- whichever
    /// is closer to this pawn; Hu 2026-12-29: 來源二選一自動最近).
    pub fn find_water_source(&self, from: (i32, i32), pawn_id: u32)
        -> Option<(i32, i32)> {
        let mut best: Option<(i32, i32, i32)> = None;
        for y in 0..self.h { for x in 0..self.w {
            if !self.is_water_source(x, y) { continue; }
            if self.target_claimed(x, y, pawn_id) { continue; }
            let d = (x - from.0).abs() + (y - from.1).abs();
            if best.map_or(true, |(bd, _, _)| d < bd) {
                best = Some((d, x, y));
            }
        }}
        best.map(|(_, x, y)| (x, y))
    }

    /// Nearest station cell. Exclusive targets already claimed by
    /// another pawn's job are skipped (generic reservation), so the
    /// whole colony does not pile onto one bush/bed/workbench/wall;
    /// depleted trees (quantity 0) are skipped for gather but remain
    /// choppable. Stockpile is a zone: shared, ring offsets spread pawns.
    fn find_station(&self, station: &str, from: (i32, i32),
                    pawn_id: u32, action_id: &str) -> Option<(i32, i32)> {
        if station == "water_source" {
            return self.find_water_source(from, pawn_id);
        }
        // (rank, dist, x, y): dedicated station (rank 0) beats the
        // generic workbench fallback (rank 1) regardless of distance.
        let mut best: Option<(u8, i32, i32, i32)> = None;
        for y in 0..self.h { for x in 0..self.w {
            let rank = match station {
                "stockpile" => if self.zone_at(x, y) == Some(ZoneKind::Stockpile) { 0 } else { continue },
                "any" => if self.object_at(x, y).is_none()
                    && self.walkable_at(x, y) { 0 } else { continue },
                _ => match self.object_at(x, y) {
                    Some(k) if station_kind(station) == Some(k) => 0,
                    Some(k) if station_matches(station, k) => 1,
                    _ => continue,
                },
            };
            if station != "stockpile" && self.target_claimed(x, y, pawn_id) { continue; }
            // assigned beds are reserved for their owner (Assign panel)
            if station == "bed" && self.pawns.iter().any(|q|
                q.alive && q.id != pawn_id && q.bed == Some((x, y))) {
                continue;
            }
            if action_id == "core:gather"
                && self.object_state_at(x, y).map_or(false, |st| st.quantity <= 0) {
                continue;
            }
            let d = (x - from.0).abs() + (y - from.1).abs();
            if best.map_or(true, |(br, bd, _, _)| (rank, d) < (br, bd)) {
                best = Some((rank, d, x, y));
            }
        }}
        best.map(|(_, _, x, y)| (x, y))
    }

    /// Validate an intent against the registry and world state, then queue it
    /// as a job. This is the only door through which L3/player intent acts.
    pub fn submit_intent(&mut self, intent: Intent) -> Result<(), String> {
        // Right-click "施工" order: not a registry action; params pin the
        // blueprint cell. Delegates so replay of the command log works.
        if intent.action_id == "core:build_blueprint" {
            let (x, y) = (intent.params["x"].as_i64().unwrap_or(-1) as i32,
                          intent.params["y"].as_i64().unwrap_or(-1) as i32);
            return self.order_build(intent.pawn_id, x, y);
        }
        // Work priorities gate autonomous (L2/L3) assignment; a direct
        // player order always goes through.
        if intent.source != "player" {
            if let Some(g) = action_work_group(&intent.action_id) {
                if let Some(p) = self.pawns.iter().find(|p| p.id == intent.pawn_id) {
                    if p.work_priority(g) == 0 {
                        return Err(format!("work group {g} disabled for pawn"));
                    }
                }
            }
        }
        let def = self.registry.get(&intent.action_id)
            .ok_or_else(|| format!("unknown action {}", intent.action_id))?.clone();
        let pi = self.pawns.iter().position(|p| p.id == intent.pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {} not available", intent.pawn_id))?;
        // eat consumes one diet-policy edible, not fixed "food"
        let eat_item: Option<String> = if intent.action_id == "core:eat" {
            let p = &self.pawns[pi];
            match self.edible_items(p).iter()
                .find(|k| self.stock_of(k) > 0) {
                Some(k) => Some(k.to_string()),
                None => return Err("insufficient edible food (diet policy)".into()),
            }
        } else { None };
        if eat_item.is_none() {
            for (k, v) in &def.consumes {
                if self.stock_of(k) < *v { return Err(format!("insufficient {k}")); }
            }
        }
        let from = (self.pawns[pi].x, self.pawns[pi].y);
        // Targeted intent (right-click menu): params {x,y} pins the job
        // to that exact cell instead of the nearest station.
        let target = match (intent.params["x"].as_i64(), intent.params["y"].as_i64()) {
            (Some(x), Some(y)) => Some((x as i32, y as i32)), _ => None };
        let (mut tx, mut ty) = if let Some((x, y)) = target {
            if !self.in_bounds(x, y) { return Err("target out of bounds".into()); }
            let ok = match intent.action_id.as_str() {
                // demolish: any built object except trees (chop those);
                // untargeted demolish stays wall-only via find_station
                "core:demolish" => matches!(self.object_at(x, y),
                    Some(k) if k != ObjKind::Tree && k != ObjKind::BerryBush),
                "core:chop" => self.object_at(x, y) == Some(ObjKind::Tree),
                "core:gather" =>
                    self.object_at(x, y) == Some(ObjKind::BerryBush)
                    && self.object_state_at(x, y)
                        .map_or(false, |st| st.quantity > 0),
                "core:fetch_water" => self.is_water_source(x, y),
                "core:sleep" => self.object_at(x, y) == Some(ObjKind::Bed)
                    && !self.pawns.iter().any(|q| q.alive
                        && q.id != intent.pawn_id && q.bed == Some((x, y))),
                "core:sow" => self.zone_at(x, y) == Some(ZoneKind::Growing)
                    && self.crop_at(x, y).is_none(),
                "core:harvest" => self.crop_at(x, y)
                    .map_or(false, |c| c.growth >= 1.0),
                _ if station_kind(&def.station).is_some() =>
                    self.object_at(x, y)
                        .map_or(false, |k| station_matches(&def.station, k)),
                _ if def.station == "stockpile" =>
                    self.zone_at(x, y) == Some(ZoneKind::Stockpile),
                _ => true,
            };
            if !ok { return Err(format!("invalid target for {}", intent.action_id)); }
            if def.station != "stockpile"
                && self.target_claimed(x, y, intent.pawn_id) {
                return Err("target already claimed by another pawn".into());
            }
            (x, y)
        } else if intent.action_id == "core:sleep"
            && self.pawns[pi].bed.map_or(false, |(bx, by)|
                self.object_at(bx, by) == Some(ObjKind::Bed)
                && !self.target_claimed(bx, by, intent.pawn_id)) {
            self.pawns[pi].bed.unwrap() // assigned bed first (Assign)
        } else {
            self.find_station(&def.station, from, intent.pawn_id, &intent.action_id)
                .ok_or_else(|| format!("no station for {}", def.station))?
        };
        if def.station == "stockpile" {
            let ring = [(2,0),(-2,0),(0,2),(0,-2),(2,2),(-2,-2),(2,-2),(-2,2)];
            let (dx, dy) = ring[(intent.pawn_id as usize) % ring.len()];
            tx += dx; ty += dy;
        }
        if intent.source != "player"
            && !self.pawns[pi].in_allowed_area(tx, ty) {
            return Err("target outside allowed area".into());
        }
        if let Some(item) = &eat_item { self.deduct(item, 1); }
        else { for (k, v) in &def.consumes { self.deduct(k, *v); } }
        let work_ticks = if def.id == "core:fetch_water" {
            self.params.water.fetch_work } else { def.work_ticks };
        self.pawns[pi].job = Some(Job { action_id: def.id.clone(), tx, ty, work_left: work_ticks, stack_id: None, blueprint_id: None, bill_id: None, carrying: eat_item.map(|i| (i, 1)), carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0 });
        let decided_by = match intent.source.as_str() {
            "player" => "player", "l3" => "l3",
            "l2_direction" => "l2_direction",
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
            ai_summary: self.pawns[pi].direction.as_ref()
                .map(|d| if d.raw_summary.is_empty() { d.rationale.clone() }
                     else { d.raw_summary.clone() }).unwrap_or_default(),
            direction_influence: decided_by == "l2_direction",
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
                let Some(cost) = self.move_cost_at(nx, ny) else { continue };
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


    /// Day/night clock: tick 0 = midnight, ticks_per_day ticks per day
    /// (3600 = 150 ticks/hour). Single source for client tint, solar
    /// power and sleep schedule so they can never drift apart.
    pub fn hour_of_day(&self) -> f32 {
        (self.tick % self.params.daynight.ticks_per_day) as f32
            / self.params.daynight.ticks_per_day as f32 * 24.0
    }
    pub fn is_night(&self) -> bool {
        let h = self.hour_of_day();
        let d = &self.params.daynight;
        if d.night_start_hour <= d.night_end_hour {
            h >= d.night_start_hour && h < d.night_end_hour
        } else { h >= d.night_start_hour || h < d.night_end_hour }
    }
    /// 0 at night, 1 at noon; sunrise 06:00, sunset 18:00.
    pub fn daylight(&self) -> f64 {
        (((self.hour_of_day() as f64 - 6.0) / 12.0) * std::f64::consts::PI)
            .sin().clamp(0.0, 1.0)
    }
    pub fn day_phase(&self) -> &'static str {
        match self.hour_of_day() {
            h if (5.0..8.0).contains(&h) => "dawn",
            h if (8.0..17.0).contains(&h) => "day",
            h if (17.0..20.0).contains(&h) => "dusk",
            _ => "night",
        }
    }
    /// Season from the day count: days_per_season days each, spring
    /// first. Crops only grow in their Def seasons (winter = dormant
    /// for all current crops).
    pub fn season(&self) -> &'static str {
        let day = self.tick / self.params.daynight.ticks_per_day.max(1);
        let per = self.params.agriculture.days_per_season.max(1);
        ["spring", "summer", "autumn", "winter"]
            [((day / per) % 4) as usize]
    }
    pub fn day_of_season(&self) -> u64 {
        let day = self.tick / self.params.daynight.ticks_per_day.max(1);
        day % self.params.agriculture.days_per_season.max(1) + 1
    }
    /// Soil fertility by terrain (params.agriculture): dirt best,
    /// grass good, shallow water suits rice, sand poor, floor/road 0.
    pub fn fertility_at(&self, x: i32, y: i32) -> f32 {
        let a = &self.params.agriculture;
        match self.terrain_at(x, y) {
            Terrain::Grass => a.fertility_grass,
            Terrain::Dirt => a.fertility_dirt,
            Terrain::Floor => a.fertility_floor,
            Terrain::Road => a.fertility_road,
            Terrain::Sand => a.fertility_sand,
            Terrain::ShallowWater => a.fertility_shallow_water,
            Terrain::DeepWater => a.fertility_deep_water,
        }
    }
    pub fn crop_at(&self, x: i32, y: i32) -> Option<&CropPlant> {
        self.crops.iter().find(|c| c.x == x && c.y == y)
    }
    fn is_night_owl(p: &Pawn) -> bool {
        p.attr.as_ref().map_or(false, |a| a.traits.iter().any(|t| t == "night_owl"))
    }
    /// Sleep schedule: at night pawns head to bed well before exhaustion
    /// (raised threshold); night owls keep the daytime threshold.
    fn sleep_threshold_for(&self, p: &Pawn) -> f32 {
        // Schedule panel drives this: a sleep block sends the pawn to
        // bed unless nearly fully rested; work/recreation blocks only
        // sleep when exhausted; anything keeps the night rule.
        match self.current_schedule(p) {
            "sleep" => 95.0,
            "work" | "recreation" => self.params.thresholds.sleep_rest,
            _ if self.is_night() && !Self::is_night_owl(p) => {
                self.params.thresholds.sleep_rest
                    .max(self.params.daynight.night_sleep_threshold)
            }
            _ => self.params.thresholds.sleep_rest,
        }
    }
    pub fn current_schedule<'a>(&self, p: &'a Pawn) -> &'a str {
        p.schedule_at(self.hour_of_day() as usize)
    }
    /// Edible items this pawn's diet policy allows, in preference
    /// order (Assign panel). Herb is medicine, not food.
    pub fn edible_items(&self, p: &Pawn) -> &'static [&'static str] {
        match p.diet_policy.as_str() {
            "fresh" => &["food", "potato", "rice"],
            "preserved" => &["preserved_food"],
            "vegetarian" => &["potato", "rice"],
            _ => &["preserved_food", "food", "potato", "rice"],
        }
    }
    fn edible_stock(&self, p: &Pawn) -> i64 {
        self.edible_items(p).iter().map(|k| self.stock_of(k)).sum()
    }

    /// Direction work-chain expansion (Hu 2026-12-29): AI sets a
    /// goal like "get clean water", but a single focus action does
    /// not connect to daily work when its input is missing. L2
    /// expands the focus into the chain step that is actually
    /// doable now: purify -> fetch raw water first; food -> harvest
    /// mature crops / gather; build -> chop for planks, saw (bill
    /// dispatch), then construct. Hauling/production/construction
    /// dispatch also prefers the directed pawn for chain groups
    /// (see idle_worker_for_target), so the whole chain -- not just
    /// one action -- follows the direction.
    fn direction_chain(&self, p: &Pawn)
        -> Option<(String, Option<(i32, i32)>)> {
        let a = p.direction.as_ref()?.focus_action.clone()?;
        let purify = self.registry.ids().into_iter()
            .find(|id| id.contains("purify_water"));
        let mature_crop = self.crops.iter()
            .filter(|c| c.growth >= 1.0)
            .min_by_key(|c| (c.x - p.x).abs() + (c.y - p.y).abs())
            .map(|c| (c.x, c.y));
        let empty_growing = (0..self.h).flat_map(|y| (0..self.w)
            .map(move |x| (x, y)))
            .filter(|&(x, y)| self.zone_at(x, y)
                        == Some(ZoneKind::Growing)
                    && self.crop_at(x, y).is_none()
                    && self.object_at(x, y).is_none())
            .min_by_key(|&(x, y)| (x - p.x).abs() + (y - p.y).abs());
        let food_step = |sim: &Self| -> (String, Option<(i32, i32)>) {
            if let Some(cell) = mature_crop {
                ("core:harvest".into(), Some(cell))
            } else { let _ = sim; ("core:gather".into(), None) }
        };
        // fetch bound: stock + trips underway already cover the
        // clean-water gap -> this pawn does something else instead
        // of the whole directed colony fetching at once
        let fetch_bounded = {
            let clean_gap = self.params.production.clean_water_target
                - self.stock_of("clean_water");
            let need = if clean_gap > 0 { clean_gap }
                else { self.params.water.raw_water_target };
            let fetching = self.pawns.iter().filter(|q| q.alive
                && q.id != p.id && q.job.as_ref().map_or(false, |j|
                    j.action_id == "core:fetch_water")).count() as i64;
            self.stock_of("raw_water")
                + fetching * self.params.water.fetch_yield.max(1)
                >= need
        };
        if a.contains("purify_water") {
            // 淨水方向: no raw water -> go fetch it first
            if self.stock_of("raw_water") >= 2 {
                return Some((a, None));
            }
            return if fetch_bounded { None }
                else { Some(("core:fetch_water".into(), None)) };
        }
        if a == "core:fetch_water" {
            // 取水方向: enough raw + clean still low -> purify next
            if self.stock_of("raw_water") >= 2
                && self.stock_of("clean_water")
                    < self.params.production.clean_water_target {
                if let Some(pu) = purify { return Some((pu, None)); }
            }
            return if fetch_bounded { None } else { Some((a, None)) };
        }
        if a.contains("preserve_food") {
            return Some(if self.stock_of("food") >= 2 {
                (a, None) } else { food_step(self) });
        }
        if a.contains("repair_machine") {
            if self.stock_of("parts") >= 1 { return Some((a, None)); }
            let node = self.resources.iter()
                .filter(|r| r.quantity > 0 && r.yield_item == "parts")
                .min_by_key(|r| (r.x as i32 - p.x).abs()
                              + (r.y as i32 - p.y).abs())
                .map(|r| (r.x.floor() as i32, r.y.floor() as i32));
            return node.map(|cell| ("core:mine".into(), Some(cell)));
        }
        match a.as_str() {
            // 食物方向: harvest what is ripe, else gather berries
            // (sowing is dispatched by farming, directed pawn first)
            "core:gather" => return Some(food_step(self)),
            "core:harvest" => return Some(
                if let Some(cell) = mature_crop {
                    ("core:harvest".into(), Some(cell))
                } else if let Some(cell) = empty_growing {
                    ("core:sow".into(), Some(cell))
                } else { ("core:gather".into(), None) }),
            "core:sow" => return Some(
                if let Some(cell) = empty_growing {
                    ("core:sow".into(), Some(cell))
                } else { food_step(self) }),
            // 蓋房方向: chop for plank material, then construction;
            // sawing itself is a bill (dispatch prefers this pawn)
            "core:build_wall" | "core:build_blueprint" => {
                let plank_need = self.blueprint_demand("plank");
                if plank_need > self.stock_of("plank")
                    && self.stock_of("wood") < plank_need / 3 + 2 {
                    return Some(("core:chop".into(), None));
                }
                if let Some(bp) = self.blueprints.iter()
                    .filter(|b| !b.done && b.move_from.is_none())
                    .min_by_key(|b| (b.x - p.x).abs()
                                  + (b.y - p.y).abs()) {
                    return Some(("core:build_blueprint".into(),
                                 Some((bp.x, bp.y))));
                }
                if self.stock_of("wood") < 2 {
                    return Some(("core:chop".into(), None));
                }
                return Some((a, None));
            }
            _ => {}
        }
        // generic: missing input -> the action that produces it
        if let Some(def) = self.registry.get(&a) {
            for (k, v) in &def.consumes {
                if self.stock_of(k) < *v {
                    return match k.as_str() {
                        "raw_water" =>
                            Some(("core:fetch_water".into(), None)),
                        "clean_water" => {
                            if self.stock_of("raw_water") >= 2 {
                                Some((purify?, None))
                            } else if fetch_bounded { None }
                            else {
                                Some(("core:fetch_water".into(), None))
                            } },
                        "food" => Some(food_step(self)),
                        "wood" => Some(("core:chop".into(), None)),
                        _ => None,
                    };
                }
            }
        }
        Some((a, None))
    }
    /// Work groups a direction's chain touches; dispatch prefers
    /// the directed pawn for these, last for unrelated work.
    fn direction_chain_groups(focus: &str) -> &'static [&'static str] {
        if focus.contains("purify_water") || focus == "core:fetch_water" {
            &["gathering", "production", "hauling"]
        } else if matches!(focus, "core:gather" | "core:harvest"
                           | "core:sow")
            || focus.contains("preserve_food") {
            &["gathering", "hauling", "production"]
        } else if matches!(focus, "core:chop" | "core:build_wall"
                           | "core:build_blueprint" | "core:demolish") {
            &["gathering", "production", "construction", "hauling"]
        } else if focus.contains("repair_machine") {
            &["gathering", "production", "hauling"]
        } else if focus == "core:research" {
            &["research"]
        } else { &[] }
    }
    fn direction_chain_steps(focus: &str) -> Vec<&'static str> {
        if focus.contains("purify_water") || focus == "core:fetch_water" {
            vec!["core:fetch_water", "purify_water", "core:haul"]
        } else if matches!(focus, "core:gather" | "core:harvest"
                           | "core:sow")
            || focus.contains("preserve_food") {
            vec!["core:sow", "core:harvest", "core:gather", "core:haul"]
        } else if matches!(focus, "core:chop" | "core:build_wall"
                           | "core:build_blueprint") {
            vec!["core:chop", "make_plank", "core:deliver",
                 "core:build_blueprint"]
        } else { vec![] }
    }

    /// Why a pawn's direction is / is not driving work right now.
    /// status: none | no_focus | active | satiated | disabled |
    /// missing_input | need_override. Inspector shows this so the
    /// player can see the direction actually doing something
    /// (Hu 2026-12-29: "方向是不是真的會影響小人不明確").
    /// chain_step is the expanded step L2 will actually assign
    /// (e.g. focus purify + no raw water -> chain_step fetch).
    pub fn direction_effect(&self, p: &Pawn) -> serde_json::Value {
        let Some(d) = &p.direction else {
            return serde_json::json!({"status": "none"}); };
        let Some(a) = &d.focus_action else {
            return serde_json::json!({"status": "no_focus",
                "goal": self.locale.tr(&d.goal_key)}); };
        let def = self.registry.get(a);
        let chain = self.direction_chain(p);
        let (mut status, mut target, mut stock) = ("active", None, None);
        let chain_group_disabled = chain.as_ref()
            .and_then(|(step, _)| action_work_group(step))
            .map_or(false, |g| p.work_priority(g) == 0);
        if action_work_group(a)
            .map_or(false, |g| p.work_priority(g) == 0)
            || chain_group_disabled {
            status = "disabled"; // Work panel group switched off
        } else if p.sleep < self.sleep_threshold_for(p)
            || (p.hunger < self.params.thresholds.hunger_eat
                && self.edible_stock(p) > 0) {
            status = "need_override"; // survival still first
        } else if let Some(def) = def {
            if !def.produces.is_empty() {
                // Satiated only at target x multiplier: at the plain
                // production target the direction died within minutes
                // and looked like it did nothing.
                let mult = self.params.ai.direction_target_multiplier.max(1);
                let mut all_full = true;
                for k in def.produces.keys() {
                    let t = match k.as_str() {
                        "food" => Some(self.params.production.food_target),
                        "wood" => Some(self.params.production.wood_target),
                        "clean_water" =>
                            Some(self.params.production.clean_water_target),
                        "preserved_food" =>
                            Some(self.params.production.preserved_food_target),
                        // raw water is a buffer: no multiplier,
                        // else fetchers hoard 4x the buffer
                        "raw_water" => Some(
                            self.params.water.raw_water_target
                                / mult.max(1)),
                        _ => None,
                    };
                    if let Some(t) = t {
                        target = Some(t * mult);
                        stock = Some(self.stock_of(k));
                        if self.stock_of(k) < t * mult { all_full = false; }
                    } else { all_full = false; }
                }
                if all_full { status = "satiated"; }
            }
            if status == "active" && chain.is_none()
                && !def.consumes.iter()
                    .all(|(k, v)| self.stock_of(k) >= *v) {
                status = "missing_input";
            }
        }
        let chain_step = chain.as_ref().map(|(step, _)| step.clone());
        serde_json::json!({"status": status, "focus": a,
            "goal": self.locale.tr(&d.goal_key),
            "source": d.source, "target_stock": target, "stock": stock,
            "chain": Self::direction_chain_steps(a),
            "chain_step": chain_step,
            "driving": status == "active"
                && p.job.as_ref().map_or(false, |j|
                    &j.action_id == a
                    || chain_step.as_deref()
                        == Some(j.action_id.as_str())
                    || j.action_id == "core:haul"
                    || j.action_id == "core:bill"
                    || j.action_id == "core:deliver")})
    }
    fn direction_drives(&self, p: &Pawn)
        -> Option<(String, Option<(i32, i32)>)> {
        let eff = self.direction_effect(p);
        if eff["status"] == "active" {
            self.direction_chain(p)
        } else { None }
    }

    /// L2 Utility AI: pick a job for an idle pawn from needs + stock.
    /// Returns (action, driven_by_direction) for the decision audit.
    /// Survival crisis: no drinking water, no food, or this pawn
    /// is hungry/exhausted. Not a chat ban: survival work
    /// (fetch/purify/gather/eat/sleep, direction chains) outranks
    /// socialising, relaxing is off the table, and conversation
    /// that does happen is about the shortage and the counter-
    /// measure (pick_social_topic), not leisure.
    fn survival_critical(&self, p: &Pawn) -> bool {
        p.hunger < self.params.thresholds.hunger_eat
            || p.sleep < self.sleep_threshold_for(p)
            || self.stock_of("clean_water") <= 0
            || self.stock_of("food") + self.stock_of("preserved_food")
                <= 0
    }
    fn utility_choice_ex(&self, p: &Pawn)
        -> Option<(String, bool, Option<(i32, i32)>)> {
        if p.sleep < self.sleep_threshold_for(p) {
            return Some(("core:sleep".into(), false, None)); }
        if p.hunger < self.params.thresholds.hunger_eat
            && self.edible_stock(p) > 0 {
            return Some(("core:eat".into(), false, None)); }
        // Direction focus outranks every other autonomous choice
        // (non-critical needs, recreation block, discretionary work);
        // only survival (above), player designations/orders (dispatch
        // runs before L2) and a disabled Work group beat it. Critical
        // belonging/entertainment (<15) still breaks through so a
        // directed pawn does not socially collapse.
        if p.belonging >= 15.0 && p.entertainment >= 15.0 {
            if let Some((a, target)) = self.direction_drives(p) {
                return Some((a, true, target));
            }
        }
        let sched = self.current_schedule(p).to_string();
        let crisis = self.survival_critical(p);
        let social_floor = if sched == "work" { 15.0 }
            else { self.params.thresholds.belonging_socialize };
        if !crisis && p.belonging < social_floor
            && p.work_priority("social") > 0 {
            return Some(("core:socialize".into(), false, None)); }
        if p.hygiene < self.params.thresholds.hygiene_wash
            && self.stock_of("clean_water") > 0 {
            return Some(("core:wash".into(), false, None)); }
        let ent_threshold = self.params.thresholds.entertainment_relax
            - p.attr.as_ref().map(|a| a.personality.diligence as f32)
                .unwrap_or(0.0) / 100.0
                * self.params.personality.diligence_entertainment_threshold;
        let ent_floor = if sched == "work" { 15.0 } else { ent_threshold };
        if !crisis && p.entertainment < ent_floor
            && p.work_priority("social") > 0 {
            return Some(("core:relax".into(), false, None)); }
        if sched == "recreation" && p.work_priority("social") > 0
            && !crisis {
            return Some((if (p.id as u64 + self.tick / 200) % 2 == 0 {
                "core:relax".into() } else { "core:socialize".into() },
                false, None));
        }
        if p.mood < self.params.thresholds.mood_drink
            && self.stock_of("clean_water") > 0 {
            return Some(("core:drink_water".into(), false, None)); }
        // Discretionary work candidates, chosen by Work-panel priority
        // (1 first .. 4 last, 0 = disabled); ties keep the order below.
        let mut cands: Vec<(u8, usize, String)> = vec![];
        let push_cand = |prio: u8, order: usize, action: &str,
                             cands: &mut Vec<(u8, usize, String)>| {
            if prio > 0 { cands.push((prio, order, action.into())); }
        };
        // construction material chain: pending blueprints needing planks
        // outrank gathering within the same priority, so wood gets
        // chopped for sawing
        if self.blueprint_demand("plank") > self.stock_of("plank")
            && self.stock_of("wood") < self.blueprint_demand("plank") / 3 + 2 {
            push_cand(p.work_priority("gathering"), 0, "core:chop", &mut cands);
        }
        // mod actions discovered purely through the registry (production)
        if self.registry.get("example.survival_workshop:purify_water").is_some()
            && self.stock_of("raw_water") >= 2 && p.known_stock.get("clean_water").copied().unwrap_or(0) < self.params.production.clean_water_target {
            push_cand(p.work_priority("production"), 1,
                      "example.survival_workshop:purify_water", &mut cands);
        }
        // water chain: clean water low and not enough raw water to
        // purify -> fetch from the nearest river bank / well
        {
            // only fetch while stock + trips already underway do
            // not yet cover the raw water the clean-water gap needs
            // (otherwise the whole colony fetches at once)
            let clean_gap = self.params.production.clean_water_target
                - self.stock_of("clean_water");
            let fetching = self.pawns.iter().filter(|q| q.alive
                && q.job.as_ref().map_or(false, |j|
                    j.action_id == "core:fetch_water")).count() as i64;
            if clean_gap > 0
                && p.known_stock.get("clean_water").copied()
                    .unwrap_or(0)
                    < self.params.production.clean_water_target
                && self.stock_of("raw_water")
                    + fetching * self.params.water.fetch_yield.max(1)
                    < clean_gap {
                push_cand(p.work_priority("gathering"), 1,
                          "core:fetch_water", &mut cands);
            }
        }
        if self.registry.get("example.survival_workshop:preserve_food").is_some()
            && self.stock_of("food") >= 12 && p.known_stock.get("preserved_food").copied().unwrap_or(0) < self.params.production.preserved_food_target {
            push_cand(p.work_priority("production"), 2,
                      "example.survival_workshop:preserve_food", &mut cands);
        }
        if p.known_stock.get("food").copied().unwrap_or(0) < self.params.production.food_target && self.stock_of("food") < self.params.production.food_target * 3 {
            push_cand(p.work_priority("gathering"), 3, "core:gather", &mut cands);
        }
        if p.known_stock.get("wood").copied().unwrap_or(0) < self.params.production.wood_target && self.stock_of("wood") < self.params.production.wood_target * 3 {
            push_cand(p.work_priority("gathering"), 4, "core:chop", &mut cands);
        }
        if p.hunger < self.params.thresholds.hunger_eat_late && self.edible_stock(p) > 0 {
            return Some(("core:eat".into(), false, None));
        }
        let bench_claimed = self.pawns.iter().any(|q| q.id != p.id && q.alive
            && q.job.as_ref().map_or(false, |j| self.registry.get(&j.action_id)
                .map_or(false, |d| d.station == "research_bench")))
            || !(0..self.h).any(|y| (0..self.w).any(|x|
                self.object_at(x, y) == Some(ObjKind::ResearchBench)));
        if self.current_tech.is_some() && !bench_claimed {
            push_cand(p.work_priority("research"), 5, "core:research", &mut cands);
        }
        if !cands.is_empty() {
            cands.sort_by_key(|(prio, order, _)| (*prio, *order));
            return Some((cands[0].2.clone(), false, None));
        }
        // idle default: socialize/relax/research rotation, never infinite
        // production; disabled groups are skipped in the rotation
        if sched == "work" {
            // work block idle default: research if a bench is free,
            // else stay idle for logistics/designation dispatch
            if !bench_claimed && p.work_priority("research") > 0 {
                return Some(("core:research".into(), false, None));
            }
            return None;
        }
        let rotation: Vec<&str> = match (p.id as u64 + self.tick / 200) % 3 {
            0 => vec!["core:socialize", "core:relax"],
            1 => vec!["core:relax", "core:socialize"],
            _ => vec!["core:research", "core:relax", "core:socialize"],
        };
        for a in rotation {
            // crisis idle: talk (about the shortage) or research,
            // never relax; survival candidates above already ran
            if crisis && a == "core:relax" { continue; }
            if a == "core:research" && bench_claimed { continue; }
            if action_work_group(a).map_or(true, |g| p.work_priority(g) > 0) {
                return Some((a.into(), false, None));
            }
        }
        None
    }
    fn utility_choice(&self, p: &Pawn) -> Option<String> {
        self.utility_choice_ex(p).map(|(a, _, _)| a)
    }

    /// Idle pawn available for logistics/production: survival needs
    /// (eat/sleep) outrank construction, otherwise a big prefab would
    /// claim every pawn until they starve.
    /// Idle pawn for a work group: survival needs outrank work, the
    /// group must not be disabled, lowest priority number first, then
    /// highest relevant skill (construction for building), then id.
    fn idle_worker_for(&self, group: Option<&str>) -> Option<usize> {
        self.idle_worker_for_target(group, None, None)
    }
    /// Idle worker for a group + optional target cell (allowed-area
    /// filter) + optional skill override (farming/mining sort).
    /// Schedule: sleep/recreation blocks are not dispatched to work
    /// (a fully-rested pawn in a sleep block may work).
    fn idle_worker_for_target(&self, group: Option<&str>,
        target: Option<(i32, i32)>, skill_override: Option<&str>)
        -> Option<usize> {
        let skill = skill_override.unwrap_or(match group {
            Some("construction") => "construction",
            Some("production") => "crafting",
            Some("gathering") => "gathering",
            Some("research") => "research",
            _ => "",
        });
        self.pawns.iter().enumerate()
            .filter(|(_, p)| p.alive && p.job.is_none()
                && p.hunger >= self.params.thresholds.hunger_eat
                && p.sleep >= self.sleep_threshold_for(p)
                && !matches!(self.current_schedule(p), "recreation")
                && group.map_or(true, |g| p.work_priority(g) > 0)
                && target.map_or(true, |(x, y)| p.in_allowed_area(x, y)))
            .min_by_key(|(_, p)| (
                // Direction chain: the directed pawn is picked FIRST
                // for dispatch in its chain groups (fetch/purify/
                // haul, sow/harvest, saw/deliver/build) and LAST for
                // unrelated work, so the whole chain follows the
                // direction instead of one isolated action.
                match p.direction.as_ref()
                    .and_then(|d| d.focus_action.as_deref()) {
                    Some(f) if group.map_or(false, |g|
                        Self::direction_chain_groups(f).contains(&g))
                        => 0u8,
                    Some(_) if self.direction_drives(p).is_some() => 2,
                    _ => 1,
                },
                group.map_or(3, |g| p.work_priority(g)),
                std::cmp::Reverse(p.skill_level(skill)), p.id))
            .map(|(i, _)| i)
    }

    /// Farming dispatch: harvest mature plants first, then sow empty
    /// growing-zone cells whose crop is in season and the soil is
    /// fertile enough. One pawn per cell (generic reservation);
    /// worker choice by gathering priority, then farming skill.
    /// Harvested yield drops on the ground and is hauled by logistics.
    fn assign_farming(&mut self) {
        let season = self.season().to_string();
        let mut cells: Vec<(i32, i32)> = vec![];
        for y in 0..self.h { for x in 0..self.w {
            if self.zone_at(x, y) == Some(ZoneKind::Growing) {
                cells.push((x, y));
            }
        }}
        // mature harvests before sowing
        cells.sort_by_key(|&(x, y)| {
            let mature = self.crop_at(x, y)
                .map_or(false, |c| c.growth >= 1.0);
            (!mature, y, x)
        });
        for (x, y) in cells {
            if self.target_claimed(x, y, u32::MAX) { continue; }
            let action = match self.crop_at(x, y) {
                Some(c) if c.growth >= 1.0 => "core:harvest",
                Some(_) => continue, // still growing
                None => {
                    if self.object_at(x, y).is_some() { continue; }
                    let crop = self.growing_crop
                        .get(&format!("{x},{y}")).cloned()
                        .unwrap_or_else(|| "potato".into());
                    let Some(def) = crop_def(&crop) else { continue };
                    if self.fertility_at(x, y) < def.min_fertility {
                        continue;
                    }
                    if !def.seasons.iter().any(|sn| sn == &season) {
                        continue; // out of season: do not sow
                    }
                    "core:sow"
                }
            };
            let Some(pi) = self.idle_worker_for_target(
                Some("gathering"), Some((x, y)), Some("farming"))
                else { break };
            let work = if action == "core:sow" {
                self.params.agriculture.sow_work
            } else { self.params.agriculture.harvest_work };
            let pid = self.pawns[pi].id;
            self.pawns[pi].job = Some(Job {
                action_id: action.into(), tx: x, ty: y,
                work_left: work, stack_id: None, blueprint_id: None,
                bill_id: None, carrying: None, carrying_object: None,
                carrying_state: None, phase: 0, work_acc: 0.0 });
            self.record_decision(pid, action, "designation");
        }
    }

    fn assign_logistics(&mut self) {
        // Blueprints: at most ONE pawn per blueprint (deliver or build);
        // different blueprints progress in parallel with different pawns.
        for bi in 0..self.blueprints.len() {
            if self.blueprints[bi].done { continue; }
            let bp = self.blueprints[bi].clone();
            let claimed = self.pawns.iter().any(|q| q.alive
                && q.job.as_ref().map_or(false, |j| j.blueprint_id == Some(bp.id)));
            if claimed { continue; }
            // Relocation blueprint: pawn picks the furniture up at the
            // source cell and reinstalls it at the blueprint cell.
            // Source claimed by another exclusive job (sleeping in the
            // bed, working at the bench) -> wait, do not yank it away.
            if let Some((fx, fy)) = bp.move_from {
                if self.object_at(fx, fy).is_none() {
                    self.blueprints[bi].done = true; // source gone: cancel
                    continue;
                }
                if self.target_claimed(fx, fy, u32::MAX) { continue; }
                let Some(pi) = self.idle_worker_for_target(Some("construction"), Some((bp.x, bp.y)), None)
                    else { break };
                self.pawns[pi].job = Some(Job { action_id: "core:move_object".into(),
                    tx: fx, ty: fy, work_left: 0,
                    stack_id: None, blueprint_id: Some(bp.id), bill_id: None,
                    carrying: None, carrying_object: None, carrying_state: None,
                    phase: 0, work_acc: 0.0 });
                continue;
            }
            let Some(pi) = self.idle_worker_for_target(Some("construction"), Some((bp.x, bp.y)), None)
                else { break };
            let ready = bp.needs.iter()
                .all(|(k, v)| bp.delivered.get(k).copied().unwrap_or(0) >= *v);
            if ready {
                self.pawns[pi].job = Some(Job { action_id: "core:build_blueprint".into(),
                    tx: bp.x, ty: bp.y, work_left: bp.work_left,
                    stack_id: None, blueprint_id: Some(bp.id), bill_id: None, carrying: None, carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0 });
            } else if let Some(item) = bp.needs.iter()
                .find(|(k, v)| bp.delivered.get(*k).copied().unwrap_or(0) < **v)
                .map(|(k, _)| k.clone()) {
                if let Some(stack) = self.items.iter()
                    .find(|s| s.item == item && s.reserved_by.is_none() && s.count > 0).cloned() {
                    let pid = self.pawns[pi].id;
                    if let Some(st) = self.items.iter_mut().find(|s| s.id == stack.id) {
                        st.reserved_by = Some(pid); }
                    self.pawns[pi].job = Some(Job { action_id: "core:deliver".into(),
                        tx: stack.x, ty: stack.y, work_left: 0,
                        stack_id: Some(stack.id), blueprint_id: Some(bp.id), bill_id: None,
                        carrying: None, carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0 });
                }
            }
        }
        // demolish designations (Architect erase tool): one pawn each,
        // different objects in parallel; stale orders drop out
        let orders = self.demolish_orders.clone();
        self.demolish_orders = orders.into_iter()
            .filter(|&(x, y)| matches!(self.object_at(x, y),
                Some(k) if k != ObjKind::Tree)).collect();
        for &(x, y) in &self.demolish_orders.clone() {
            if self.target_claimed(x, y, u32::MAX) { continue; }
            let Some(pi) = self.idle_worker_for_target(
                Some("construction"), Some((x, y)), None)
                else { break };
            let work = self.registry.get("core:demolish")
                .map(|d| d.work_ticks).unwrap_or(25);
            self.pawns[pi].job = Some(Job { action_id: "core:demolish".into(),
                tx: x, ty: y, work_left: work,
                stack_id: None, blueprint_id: None, bill_id: None,
                carrying: None, carrying_object: None, carrying_state: None,
                phase: 0, work_acc: 0.0 });
        }
        // haul loose items to stockpile: every idle pawn, not one per
        // tick. No stockpile = hauling paused (zone_alerts warns).
        while self.has_stockpile() {
            let Some(stack) = self.loose_stack().cloned() else { break };
            if let Some(pi) = self.idle_worker_for_target(Some("hauling"), Some((stack.x, stack.y)), None) {
                let pid = self.pawns[pi].id;
                if let Some(st) = self.items.iter_mut().find(|s| s.id == stack.id) { st.reserved_by = Some(pid); }
                self.pawns[pi].job = Some(Job { action_id: "core:haul".into(),
                    tx: stack.x, ty: stack.y, work_left: 0,
                    stack_id: Some(stack.id), blueprint_id: None, bill_id: None, carrying: None, carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0 });
            } else { break; }
        }
    }

    pub fn step(&mut self) {
        // crops grow by fertility x season (out of season = dormant)
        {
            let season = self.season().to_string();
            let tpd = self.params.daynight.ticks_per_day.max(1) as f32;
            let defs = crop_defs();
            let cells: Vec<(i32, i32, String)> = self.crops.iter()
                .map(|c| (c.x, c.y, c.crop.clone())).collect();
            for (i, (x, y, crop)) in cells.iter().enumerate() {
                if let Some(def) = defs.iter().find(|d| &d.id == crop) {
                    if def.seasons.iter().any(|sn| sn == &season) {
                        let rate = self.fertility_at(*x, *y)
                            / (def.grow_days.max(0.1) * tpd);
                        self.crops[i].growth =
                            (self.crops[i].growth + rate).min(1.0);
                    }
                }
            }
        }
        // depleted berry bushes regrow gather charges
        let tick = self.tick;
        for st in self.object_state.values_mut() {
            if st.regrow_at.map_or(false, |t| tick >= t) {
                st.quantity = st.max_durability as i64;
                st.durability = st.max_durability;
                st.regrow_at = None;
            }
        }
        self.dispatch_queued_orders(); // Shift-queued player orders first
        self.assign_designations(); // colony-wide designations by Work priority
        self.assign_farming(); // sow / harvest growing zones
        self.assign_logistics(); // deterministic logistics: runs in replay too
        self.ensure_blueprint_material_bills();
        self.ensure_water_chain(); // 缺淨水 -> 自動取水 + 淨化訂單
        self.assign_bills(); // production queue (bills) at workbenches
        // L2 assigns jobs to idle pawns
        let idle: Vec<u32> = if self.auto_l2 { self.pawns.iter().filter(|p| p.alive && p.job.is_none()).map(|p| p.id).collect() } else { vec![] };
        for pid in idle {
            let choice = self.utility_choice_ex(&self.pawns[pid as usize]);
            if let Some((action_id, via_direction, target)) = choice {
                let params = match target {
                    Some((x, y)) => serde_json::json!({"x": x, "y": y}),
                    None => serde_json::json!({}),
                };
                let _ = self.submit_intent(Intent {
                    pawn_id: pid, action_id, params,
                    source: if via_direction { "l2_direction".into() }
                        else { "l2".into() },
                });
            }
        }
        // move / work
        for i in 0..self.pawns.len() {
            if !self.pawns[i].alive { continue; }
            self.pawns[i].hunger = (self.pawns[i].hunger - self.params.needs.hunger_decay).max(0.0);
            let sleep_decay = self.params.needs.sleep_decay
                * if self.is_night() && !Self::is_night_owl(&self.pawns[i]) {
                    self.params.daynight.night_sleep_decay_multiplier } else { 1.0 };
            self.pawns[i].sleep = (self.pawns[i].sleep - sleep_decay).max(0.0);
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
            let near_stockpile = self.nearest_stockpile(
                    (self.pawns[i].x, self.pawns[i].y))
                .map_or(false, |(sx, sy)|
                    (self.pawns[i].x - sx).abs() + (self.pawns[i].y - sy).abs()
                        <= self.params.needs.social_radius);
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
                // drop relocated furniture on the spot rather than lose it
                if let Some(j) = self.pawns[i].job.clone() {
                    if let Some(st) = &j.carrying_object {
                        let (px, py) = (self.pawns[i].x, self.pawns[i].y);
                        if self.object_at(px, py).is_none() {
                            if let Some(kind) = structure_kind(st) {
                                self.set_object(px, py, Some(kind));
                                if let Some(state) = j.carrying_state {
                                    self.object_state.insert(
                                        format!("{px},{py}"), state);
                                }
                                if kind == ObjKind::Terminal {
                                    self.terminals.push((px, py));
                                    self.has_terminal = true;
                                }
                            }
                        }
                        if let Some(bid) = j.blueprint_id {
                            if let Some(bp) = self.blueprints.get_mut(bid as usize) {
                                bp.done = true;
                            }
                        }
                    }
                }
                self.pawns[i].alive = false;
                let pid = self.pawns[i].id; self.emit("pawn_starved", Some(pid), &[]);
                continue;
            }
            let Some(job) = self.pawns[i].job.clone() else { continue };
            // harvest target gone (felled) or depleted: drop job, re-decide
            if job.action_id == "core:mine"
                && !self.resources.iter().any(|r| r.quantity > 0
                    && r.x.floor() as i32 == job.tx
                    && r.y.floor() as i32 == job.ty) {
                self.pawns[i].job = None;
                continue;
            }
            if job.action_id == "core:fetch_water"
                && !self.is_water_source(job.tx, job.ty) {
                self.pawns[i].job = None; // well demolished / source gone
                continue;
            }
            if (job.action_id == "core:chop"
                    && self.object_at(job.tx, job.ty) != Some(ObjKind::Tree))
                || (job.action_id == "core:gather"
                    && (self.object_at(job.tx, job.ty)
                            != Some(ObjKind::BerryBush)
                        || self.object_state_at(job.tx, job.ty)
                            .map_or(false, |st| st.quantity <= 0))) {
                self.pawns[i].job = None;
                continue;
            }
            // Collision safety net: a pawn must never stand inside a
            // blocking object (old save / spawn overlap). Push it out
            // to the nearest walkable cell instead of letting it walk
            // out through the wall.
            if !self.walkable_at(self.pawns[i].x, self.pawns[i].y) {
                if let Some((nx, ny)) = self.nearest_walkable(
                    self.pawns[i].x, self.pawns[i].y) {
                    self.pawns[i].x = nx; self.pawns[i].y = ny;
                }
            }
            let (px, py) = (self.pawns[i].x, self.pawns[i].y);
            let dist = (job.tx - px).abs() + (job.ty - py).abs();
            // goto ends ON the cell; sleep also ends ON the bed cell
            // (beds are walkable) so the lying sprite, the collision
            // tile and the anchor all agree (Hu screenshot: sleeper
            // hung off the bed, collision box in the cell below).
            // Other work jobs stop adjacent to their station.
            let onto_target = dist == 1 && self.walkable_at(job.tx, job.ty)
                && (job.action_id == "core:goto"
                    || (job.action_id == "core:sleep"
                        && self.object_at(job.tx, job.ty)
                            == Some(ObjKind::Bed)));
            if onto_target {
                self.pawns[i].x = job.tx; self.pawns[i].y = job.ty;
            } else if dist > 1 {
                if let Some((nx, ny)) = self.next_step(px, py, job.tx, job.ty)
                    .filter(|&(nx, ny)| self.walkable_at(nx, ny)) {
                    self.pawns[i].x = nx; self.pawns[i].y = ny;
                } else {
                    // unreachable: drop job, L2 will re-decide next tick
                    self.pawns[i].job = None;
                }
            } else if dist == 0
                && matches!(job.action_id.as_str(),
                    "core:build_blueprint" | "core:deliver")
                && job.blueprint_id.and_then(|bid|
                    self.blueprints.get(bid as usize))
                    .and_then(|bp| structure_kind(&bp.structure))
                    .map_or(false, |k| k.move_factor().is_none()) {
                // Standing on a wall/furniture blueprint cell: step
                // to an adjacent walkable cell and build from there
                // instead of materialising the wall around the pawn.
                if let Some((nx, ny)) = [(1,0),(-1,0),(0,1),(0,-1)].iter()
                    .map(|(dx, dy)| (px + dx, py + dy))
                    .find(|&(nx, ny)| self.walkable_at(nx, ny)
                        && self.object_at(nx, ny)
                            != Some(ObjKind::Wall)) {
                    self.pawns[i].x = nx; self.pawns[i].y = ny;
                } else {
                    self.pawns[i].job = None; // boxed in; re-decide
                }
            } else if job.work_left > 0 {
                // construction speed scales with skill: 0.5 + level*0.075
                // work per tick (level 0 slow, level 20 = 2x base)
                let speed = match job.action_id.as_str() {
                    "core:build_blueprint" | "core:build_wall"
                    | "core:move_object" =>
                        0.5 + self.pawns[i].skill_level("construction") as f32 * 0.075,
                    // farming skill: sow/harvest speed (same curve)
                    "core:sow" | "core:harvest" =>
                        0.5 + self.pawns[i].skill_level("farming") as f32 * 0.075,
                    // mining uses the gathering skill (no separate
                    // mining skill in the ADR-26 twelve)
                    "core:mine" =>
                        0.5 + self.pawns[i].skill_level("gathering") as f32 * 0.075,
                    _ => 1.0,
                };
                {
                    let j = self.pawns[i].job.as_mut().unwrap();
                    j.work_acc += speed;
                    while j.work_acc >= 1.0 && j.work_left > 0 {
                        j.work_left -= 1; j.work_acc -= 1.0;
                    }
                    if j.work_left == 0 { j.work_acc = 0.0; }
                }
                // keep blueprint progress in sync for the progress bar
                if job.action_id == "core:build_blueprint" {
                    if let Some(bid) = job.blueprint_id {
                        let left = self.pawns[i].job.as_ref().unwrap().work_left;
                        if let Some(bp) = self.blueprints.get_mut(bid as usize) {
                            bp.work_left = left;
                        }
                    }
                }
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
                            && self.walkable_at(nx, ny)
                            && !self.pawns.iter().any(|q| q.alive && q.x == nx && q.y == ny) {
                            self.pawns[j].x = nx; self.pawns[j].y = ny; break;
                        }
                    }
                }
            }
        }
        // power: solar (day curve) + wind (variable) + fuel generator; battery buffer
        {
            let daylight = self.daylight(); // peak at noon, 0 at night
            let solar = if self.unlocked_tech.contains("solar_power") { 30.0 * daylight } else { 8.0 * daylight };
            let wind = 6.0 + 4.0 * ((self.tick as f64) * 0.01).sin().abs();
            let fuel = if self.stock_map().get("wood").copied().unwrap_or(0) > 0 { 10.0 } else { 0.0 };
            self.power_gen = solar + wind + fuel;
            let robots = self.pawns.iter().filter(|p| p.alive && p.attr.as_ref().map(|a| a.species == Species::Robot).unwrap_or(false)).count() as f64;
            let lamps = self.objects.iter().filter(|o| **o == Some(ObjKind::Lamp)).count() as f64;
            let heaters = self.objects.iter().filter(|o| **o == Some(ObjKind::Heater)).count() as f64;
            self.power_use = self.terminals.len() as f64 * 5.0 + robots * 3.0 + 4.0
                + lamps * 1.0 + heaters * 3.0;
            self.power_stored = (self.power_stored + (self.power_gen - self.power_use) * 0.01).clamp(0.0, 200.0);
        }
        // L3 triggers: daily morning refresh (07:00) + commitment due soon
        if self.ai_config.enabled {
            let tpd = self.params.daynight.ticks_per_day.max(1);
            if self.tick > tpd * 7 / 24 && self.tick % tpd == tpd * 7 / 24 {
                let ids: Vec<u32> = self.pawns.iter()
                    .filter(|q| q.alive).map(|q| q.id).collect();
                for pid in ids {
                    self.queue_ai_trigger(pid, "morning", "daily", false);
                }
            }
            let due: Vec<(u32, u32)> = self.commitments.iter()
                .filter(|c| c.status == CommitmentStatus::Pending
                    && c.deadline_tick > self.tick
                    && c.deadline_tick - self.tick <= 150)
                .map(|c| (c.promiser, c.id)).collect();
            for (pid, cid) in due {
                self.queue_ai_trigger(pid, "commitment",
                    &format!("due:{cid}"), false);
            }
        }
        self.tick += 1;
    }

    fn complete_job(&mut self, pi: usize, job: &Job) {
        if job.action_id == "core:goto" {
            self.pawns[pi].job = None;
            return;
        }
        // relocation: pick the furniture up (durability state travels
        // with it), carry it, reinstall at the blueprint cell. No
        // material cost; the object itself is hauled (RW reinstall).
        if job.action_id == "core:move_object" {
            let bid = job.blueprint_id.map(|b| b as usize);
            if job.phase == 0 {
                let Some(kind) = self.object_at(job.tx, job.ty) else {
                    if let Some(b) = bid { self.blueprints[b].done = true; }
                    self.pawns[pi].job = None; return;
                };
                let state = self.object_state_at(job.tx, job.ty).cloned();
                self.set_object(job.tx, job.ty, None);
                if kind == ObjKind::Terminal {
                    self.terminals.retain(|t| *t != (job.tx, job.ty));
                    self.has_terminal = !self.terminals.is_empty();
                }
                let (dx, dy, work) = bid
                    .and_then(|b| self.blueprints.get(b))
                    .map(|bp| (bp.x, bp.y, bp.work_left))
                    .unwrap_or((job.tx, job.ty, 0));
                let j = self.pawns[pi].job.as_mut().unwrap();
                j.carrying_object = Some(kind_structure(kind).to_string());
                j.carrying_state = state;
                j.tx = dx; j.ty = dy; j.phase = 1; j.work_left = work;
                self.pawns[pi].job = Some(j.clone());
                return;
            }
            // phase 1: install (destination reserved by the blueprint;
            // if something else got there first, drop beside it)
            let structure = job.carrying_object.clone().unwrap_or_default();
            if let Some(kind) = structure_kind(&structure) {
                let (mut dx, mut dy) = (job.tx, job.ty);
                if self.object_at(dx, dy).is_some() {
                    'outer: for r in 1..4 {
                        for (ox, oy) in [(r,0),(-r,0),(0,r),(0,-r)] {
                            let (nx, ny) = (job.tx + ox, job.ty + oy);
                            if self.in_bounds(nx, ny)
                                && self.object_at(nx, ny).is_none() {
                                dx = nx; dy = ny; break 'outer;
                            }
                        }
                    }
                }
                self.set_object(dx, dy, Some(kind));
                if let Some(state) = &job.carrying_state {
                    self.object_state.insert(format!("{dx},{dy}"), state.clone());
                }
                if kind == ObjKind::Terminal {
                    self.terminals.push((dx, dy));
                    self.has_terminal = true;
                }
                let pid = self.pawns[pi].id;
                self.emit("object_moved", Some(pid),
                          &[("structure", structure.clone())]);
            }
            if let Some(b) = bid { self.blueprints[b].done = true; }
            self.pawns[pi].job = None;
            return;
        }
        // logistics jobs: two-phase (pick up -> carry -> drop/deliver)
        if job.action_id == "core:haul" || job.action_id == "core:deliver" {
            if job.phase == 0 {
                if let Some(sid) = job.stack_id {
                    if let Some(pos) = self.items.iter().position(|s| s.id == sid) {
                        // haul destination is the nearest stockpile to the
                        // stack; none left = pause, item stays on ground
                        let dest = if job.action_id == "core:deliver" {
                            let bp = &self.blueprints[job.blueprint_id.unwrap() as usize];
                            Some((bp.x, bp.y))
                        } else {
                            self.nearest_stockpile(
                                (self.items[pos].x, self.items[pos].y))
                        };
                        let Some((tx, ty)) = dest else {
                            self.items[pos].reserved_by = None;
                            self.pawns[pi].job = None;
                            return;
                        };
                        let stack = self.items.remove(pos);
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
                        // target stockpile may have been deleted en route
                        // (delete_zone retargets; this is the safety net):
                        // nearest remaining stockpile, else drop in place
                        let (dx, dy) =
                            if self.zone_at(job.tx, job.ty)
                                == Some(ZoneKind::Stockpile) {
                                (job.tx, job.ty)
                            } else if let Some(d) = self.nearest_stockpile(
                                (self.pawns[pi].x, self.pawns[pi].y)) { d }
                            else { (self.pawns[pi].x, self.pawns[pi].y) };
                        self.spawn_item(item, *count, dx, dy);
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
            match self.blueprints[bid].structure.as_str() {
                // terrain structures replace the ground only; a tree on
                // the cell is cleared as part of laying the floor
                "floor" => { if matches!(self.object_at(bx, by),
                        Some(ObjKind::Tree | ObjKind::BerryBush)) {
                        self.set_object(bx, by, None); }
                    self.set_terrain(bx, by, Terrain::Floor) }
                "road" => self.set_terrain(bx, by, Terrain::Road),
                // zone structures designate an area (no object)
                "stockpile" => self.set_zone(bx, by, Some(ZoneKind::Stockpile)),
                "growing" => self.set_zone(bx, by, Some(ZoneKind::Growing)),
                // object structures sit on whatever terrain is below;
                // a tree on a prefab cell is cleared by construction
                "terminal" => { self.set_object(bx, by, Some(ObjKind::Terminal));
                    self.has_terminal = true; self.terminals.push((bx, by)); }
                st => if let Some(mat) = wall_material(st) {
                        self.set_wall(bx, by, mat);
                    } else {
                        self.set_object(bx, by,
                            Some(structure_kind(st).unwrap_or(ObjKind::Wall)));
                    },
            }
            self.emit("structure_completed", Some(self.pawns[pi].id),
                      &[("structure", self.blueprints[bid].structure.clone())]);
            self.pawns[pi].job = None;
            return;
        }
        if job.action_id == "core:bill" {
            if let Some(bid) = job.bill_id {
                if let Some(bill) = self.bills.iter().find(|b| b.id == bid).cloned() {
                    if let Some(recipe) = recipe_def(&bill.recipe_id) {
                        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
                        for (k, v) in &recipe.produces { self.spawn_item(k, *v, px, py); }
                        if bill.recipe_id == "repair_machine" {
                            for q in &mut self.pawns {
                                if let Some(a) = &mut q.attr {
                                    if a.species != Species::Human {
                                        a.hygiene = (a.hygiene + 40.0).min(100.0);
                                        a.safety = (a.safety + 20.0).min(100.0);
                                    }
                                }
                            }
                        }
                        if let Some(b) = self.bills.iter_mut().find(|b| b.id == bid) {
                            b.done_count += 1;
                            if b.mode == "count" {
                                b.remaining = (b.remaining - 1).max(0);
                            }
                        }
                        self.bills.retain(|b| !(b.mode == "count" && b.remaining <= 0));
                        let pid = self.pawns[pi].id;
                        self.emit("bill_completed", Some(pid),
                                  &[("recipe", bill.recipe_id.clone())]);
                    }
                }
            }
            self.pawns[pi].job = None;
            return;
        }
        let Some(def) = self.registry.get(&job.action_id).cloned() else { return };
        // validity: chop needs a tree; gather needs a berry bush
        // with charges left (trees never yield food)
        if job.action_id == "core:chop"
            && self.object_at(job.tx, job.ty) != Some(ObjKind::Tree) { return; }
        if job.action_id == "core:gather"
            && (self.object_at(job.tx, job.ty) != Some(ObjKind::BerryBush)
                || self.object_state_at(job.tx, job.ty)
                    .map_or(true, |st| st.quantity <= 0)) { return; }
        if job.action_id == "core:fetch_water"
            && !self.is_water_source(job.tx, job.ty) { return; }
        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
        if job.action_id == "core:fetch_water" {
            // yield is tunable (params.water.fetch_yield); the
            // registry def carries the default for AI tool display
            self.spawn_item("raw_water",
                self.params.water.fetch_yield, px, py);
            // a fetch designation is one trip (water never depletes,
            // so leaving it would monopolise a pawn forever)
            self.designations.retain(|d| !(d.kind == "fetch_water"
                && d.x == job.tx && d.y == job.ty));
        } else {
            for (k, v) in &def.produces { self.spawn_item(k, *v, px, py); }
        }
        match job.action_id.as_str() {
            "core:gather" => {
                let regrow = self.tick + self.params.objects.berry_regrow_ticks;
                if let Some(st) = self.object_state.get_mut(&format!("{},{}", job.tx, job.ty)) {
                    st.quantity = (st.quantity - 1).max(0);
                    st.durability = (st.durability - 1).max(0);
                    if st.quantity <= 0 { st.regrow_at = Some(regrow); }
                }
            }
            "core:chop" => self.set_object(job.tx, job.ty, None), // terrain remains
            "core:sow" => {
                if self.zone_at(job.tx, job.ty) == Some(ZoneKind::Growing)
                    && self.crop_at(job.tx, job.ty).is_none()
                    && self.object_at(job.tx, job.ty).is_none() {
                    let crop = self.growing_crop
                        .get(&format!("{},{}", job.tx, job.ty)).cloned()
                        .unwrap_or_else(|| "potato".into());
                    self.crops.push(CropPlant { x: job.tx, y: job.ty,
                        crop: crop.clone(), growth: 0.01,
                        sown_tick: self.tick });
                    self.emit("crop_sown", Some(self.pawns[pi].id),
                              &[("crop", crop)]);
                }
            }
            "core:harvest" => {
                if let Some(pos) = self.crops.iter().position(|c|
                    c.x == job.tx && c.y == job.ty && c.growth >= 1.0) {
                    let plant = self.crops.remove(pos);
                    if let Some(def) = crop_def(&plant.crop) {
                        // yield scales with fertility and farming skill
                        let fert = self.fertility_at(job.tx, job.ty);
                        let skill = self.pawns[pi].skill_level("farming");
                        let count = ((def.yield_count as f32
                            * (0.5 + fert * 0.5)
                            * (0.8 + skill as f32 * 0.04)).round() as i64)
                            .max(1);
                        self.spawn_item(&def.yield_item, count, px, py);
                        self.emit("crop_harvested",
                            Some(self.pawns[pi].id),
                            &[("crop", plant.crop.clone()),
                              ("item", def.yield_item.clone()),
                              ("count", count.to_string())]);
                    }
                }
            }
            "core:mine" => {
                let mut depleted: Option<String> = None;
                let mined = self.resources.iter_mut().find(|r|
                    r.quantity > 0 && r.x.floor() as i32 == job.tx
                    && r.y.floor() as i32 == job.ty)
                    .map(|r| {
                        r.quantity -= 1;
                        r.durability = (r.durability - 20).max(0);
                        (r.yield_item.clone(), r.yield_count,
                         if r.quantity <= 0 {
                             Some(r.kind.clone()) } else { None })
                    });
                if let Some((item, base, dep)) = mined {
                    // gathering skill bonus: +1 yield per 10 levels
                    let bonus = (self.pawns[pi]
                        .skill_level("gathering") / 10) as i64;
                    self.spawn_item(&item, base + bonus, px, py);
                    depleted = dep;
                }
                if let Some(kind) = depleted {
                    // node exhausted: remove it and its designations
                    self.resources.retain(|r| !(r.quantity <= 0
                        && r.x.floor() as i32 == job.tx
                        && r.y.floor() as i32 == job.ty));
                    self.designations.retain(|d| !(d.kind == "mine"
                        && d.x == job.tx && d.y == job.ty));
                    self.emit("resource_depleted",
                        Some(self.pawns[pi].id),
                        &[("resource", kind)]);
                }
            }
            "core:demolish" => { // object goes, floor underneath stays;
                self.demolish_orders.retain(|&c| c != (job.tx, job.ty));
                // refund roughly half the build cost
                if let Some(kind) = self.object_at(job.tx, job.ty) {
                    if kind != ObjKind::Tree && kind != ObjKind::BerryBush {
                        let wall_mat = self.object_state_at(job.tx, job.ty)
                            .and_then(|st| st.material.clone());
                        self.set_object(job.tx, job.ty, None);
                        if kind == ObjKind::Terminal {
                            self.terminals.retain(|t| *t != (job.tx, job.ty));
                            self.has_terminal = !self.terminals.is_empty();
                            self.spawn_item("parts", 1, px, py);
                        } else if kind == ObjKind::Well {
                            // half the stone blocks + a plank back
                            self.spawn_item("stone_block", 2, px, py);
                            self.spawn_item("plank", 1, px, py);
                        } else if kind == ObjKind::Wall {
                            // refund half the wall material (2 -> 1)
                            let mat = wall_mat
                                .unwrap_or_else(|| "wood".into());
                            let item = match mat.as_str() {
                                "stone" => "stone_block",
                                "metal" => "steel",
                                _ => "wood",
                            };
                            self.spawn_item(item, 1, px, py);
                        } else {
                            let refund: i64 = blueprint_cost(
                                kind_structure(kind), false)
                                .get("plank").copied().unwrap_or(0) / 2;
                            if refund > 0 {
                                self.spawn_item("plank", refund, px, py);
                            }
                        }
                    }
                } }
            "core:eat" => {
                let gain = match job.carrying.as_ref()
                    .map(|(i, _)| i.as_str()) {
                    Some("preserved_food") => 65.0,
                    Some("rice") => 50.0,
                    Some("potato") => 45.0,
                    _ => self.params.recovery.eat_hunger,
                };
                self.pawns[pi].hunger =
                    (self.pawns[pi].hunger + gain).min(100.0);
            }
            "core:socialize" => { self.socialize_completed(pi); }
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
            "core:build_wall" => self.set_wall(job.tx, job.ty, "wood"),
            _ => {}
        }
        let pid0 = self.pawns[pi].id; self.emit("action_completed", Some(pid0), &[("action", job.action_id.clone())]);
        let pid = self.pawns[pi].id;
        self.on_action_completed(pid, &job.action_id.clone());
    }


    /// Socialize completion: pick a topic from what THIS pawn knows
    /// / feels (never global state), speak a template line at once,
    /// and -- when AI is enabled and throttling allows -- queue an
    /// async L3 chat request whose line replaces the bubble when it
    /// returns. Topic pool is weighted and avoids repeating the last
    /// topic, so bubbles stop being forever "old world"
    /// (Hu 2026-12-29).
    fn socialize_completed(&mut self, pi: usize) {
        self.pawns[pi].belonging = (self.pawns[pi].belonging
            + self.params.recovery.socialize_belonging).min(100.0);
        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
        let listener = (0..self.pawns.len())
            .filter(|&j| j != pi && self.pawns[j].alive)
            .min_by_key(|&j| (self.pawns[j].x - px).abs()
                + (self.pawns[j].y - py).abs());
        if let Some(j) = listener {
            self.pawns[j].belonging = (self.pawns[j].belonging
                + self.params.recovery.socialize_other_belonging).min(100.0);
        }
        let topic = self.pick_social_topic(pi, listener);
        self.pawns[pi].knowledge.insert(topic.clone());
        if let Some(j) = listener {
            self.pawns[j].knowledge.insert(topic.clone()); // gossip
        }
        let listener_id = listener.map(|j| self.pawns[j].id);
        let line = self.template_line(pi, listener, &topic);
        self.record_speech(pi, listener_id, &topic, line, "template", "");
        let pid = self.pawns[pi].id;
        self.emit("social_topic", Some(pid), &[("topic", topic.clone())]);
        self.queue_ai_chat(pid, listener_id, &topic);
    }

    fn pick_social_topic(&mut self, pi: usize,
                         listener: Option<usize>) -> String {
        // survival anxiety dominates conversation when it happens
        if self.stock_of("clean_water") <= 0 {
            return "topic.water_shortage".into();
        }
        if self.stock_of("food") + self.stock_of("preserved_food")
            <= 0 {
            return "topic.food_shortage".into();
        }
        let p = &self.pawns[pi];
        let mut cands: Vec<(&str, u64)> = vec![("topic.old_world", 1),
            ("topic.work", 1), ("topic.season", 1)];
        let known = |k: &str| p.known_stock.get(k).copied().unwrap_or(0);
        if p.hunger < 50.0
            || known("food") < self.params.production.food_target {
            cands.push(("topic.food_shortage", 3));
        }
        if known("food") >= self.params.production.food_target * 3 {
            cands.push(("topic.good_meal", 2));
        }
        if known("wood") < self.params.production.wood_target {
            cands.push(("topic.wood_shortage", 2));
        }
        if known("clean_water")
            < self.params.production.clean_water_target {
            cands.push(("topic.water_shortage", 5));
        }
        if p.sleep < 45.0 { cands.push(("topic.tired", 3)); }
        if p.belonging < 40.0 { cands.push(("topic.lonely", 2)); }
        if p.entertainment < 40.0 { cands.push(("topic.bored", 2)); }
        if p.hygiene < 40.0 { cands.push(("topic.wash", 1)); }
        if p.safety < 40.0 { cands.push(("topic.safety", 2)); }
        if p.mood < 40.0 { cands.push(("topic.hard_times", 3)); }
        if p.mood > 75.0 { cands.push(("topic.good_day", 2)); }
        if p.direction.is_some() { cands.push(("topic.direction", 3)); }
        if self.is_night() { cands.push(("topic.night", 1)); }
        if self.commitments.iter().any(|c|
            c.promiser == p.id || c.promisee == p.id) {
            cands.push(("topic.commitment", 3));
        }
        for k in p.knowledge.iter() {
            if k.starts_with("topic.") && k != "topic.old_world" {
                // leaked &'static str is fine: topic keys are a
                // closed set, but knowledge may hold mod topics;
                // match against known keys to stay 'static.
                let known_key: Option<&'static str> = match k.as_str() {
                    "topic.food_shortage" => Some("topic.food_shortage"),
                    "topic.construction" => Some("topic.construction"),
                    "topic.commitment" => Some("topic.commitment"),
                    "topic.hard_times" => Some("topic.hard_times"),
                    "topic.wood_shortage" => Some("topic.wood_shortage"),
                    "topic.water_shortage" => Some("topic.water_shortage"),
                    "topic.direction" => Some("topic.direction"),
                    _ => None,
                };
                if let Some(kk) = known_key { cands.push((kk, 2)); }
            }
        }
        if let Some(j) = listener {
            let r = self.rel(p.id, self.pawns[j].id);
            if r.trust >= 20.0 { cands.push(("topic.friendship", 2)); }
            if r.trust <= -10.0 || r.affection <= -20.0 {
                cands.push(("topic.tension", 2));
            }
            if r.debt != 0.0 { cands.push(("topic.commitment", 2)); }
        }
        // avoid repeating the last topic when alternatives exist
        let last = self.pawns[pi].last_topic.clone();
        let pool: Vec<(&str, u64)> = cands.iter().copied()
            .filter(|(t, _)| *t != last).collect();
        let pool = if pool.is_empty() { cands } else { pool };
        let total: u64 = pool.iter().map(|(_, w)| w).sum();
        let mut roll = self.rng.below(total.max(1));
        for (t, w) in &pool {
            if roll < *w { return t.to_string(); }
            roll -= w;
        }
        pool[0].0.to_string()
    }

    /// Template fallback lines: 3 variants per topic, rotated by
    /// tick+pawn so the same topic does not always read identically.
    fn template_line(&self, pi: usize, listener: Option<usize>,
                     topic: &str) -> String {
        let zh = self.locale.lang.starts_with("zh");
        let name = listener.map(|j| self.pawns[j].name
            .split(['·', '（', '(']).next().unwrap_or("").to_string())
            .unwrap_or_default();
        let goal = self.pawns[pi].direction.as_ref()
            .map(|d| self.locale.tr(&d.goal_key)).unwrap_or_default();
        let variants: &[&str] = match (topic, zh) {
            ("topic.food_shortage", true) => &[
                "食物不夠了，得多採些漿果。",
                "糧食見底——先採集，田裡也要種起來。",
                "下一餐還沒著落，先去找吃的。"],
            ("topic.food_shortage", false) => &[
                "Food is running low; we need more berries.",
                "The stores worry me.", "Next meal is not sorted yet."],
            ("topic.wood_shortage", true) => &[
                "木材不夠，蓋東西會卡住。", "得再砍些樹囤木材。",
                "木頭快用完了。"],
            ("topic.wood_shortage", false) => &[
                "We are short on wood.", "More trees need felling.",
                "Building will stall without timber."],
            ("topic.water_shortage", true) => &[
                "沒淨水了，得去河邊取生水回來淨化。",
                "水不夠喝——我去取水，你顧爐灶淨化。",
                "口渴不是辦法，先把水鏈接起來。"],
            ("topic.water_shortage", false) => &[
                "No clean water; fetch raw water and purify it.",
                "Water is short — I fetch, you run the stove.",
                "Thirst is no plan; get the water chain going."],
            ("topic.tired", true) => &[
                "我累壞了，想早點睡。", "眼皮好重……", "今天的工作量真大。"],
            ("topic.tired", false) => &[
                "I am exhausted.", "My eyelids are heavy.",
                "Long day of work."],
            ("topic.lonely", true) => &[
                "有你在旁邊真好。", "最近總覺得一個人。", "陪我聊聊吧。"],
            ("topic.lonely", false) => &[
                "Good to have you near.", "Felt alone lately.",
                "Stay and talk a while."],
            ("topic.bored", true) => &[
                "好無聊，想找點樂子。", "日子過得有點悶。", "有什麼新鮮事嗎？"],
            ("topic.bored", false) => &[
                "I am bored stiff.", "Days feel dull.",
                "Anything new happening?"],
            ("topic.wash", true) => &[
                "想好好洗個澡。", "身上都是灰。", "淨水夠的話想清洗一下。"],
            ("topic.wash", false) => &[
                "I could use a wash.", "Covered in dust.",
                "A rinse would help."],
            ("topic.safety", true) => &[
                "這附近安全嗎？", "晚上總覺得不安。", "圍牆蓋好會安心些。"],
            ("topic.safety", false) => &[
                "Is it safe around here?", "Nights make me uneasy.",
                "Walls would help me sleep."],
            ("topic.hard_times", true) => &[
                "最近真辛苦。", "日子不好過，但還撐得住。", "希望明天好一點。"],
            ("topic.hard_times", false) => &[
                "Hard times lately.", "We are holding on, barely.",
                "Hope tomorrow is kinder."],
            ("topic.good_day", true) => &[
                "今天心情不錯。", "這樣過日子也挺好。", "感覺一切在變好。"],
            ("topic.good_day", false) => &[
                "Good day today.", "Life here is not bad.",
                "Things feel like they are improving."],
            ("topic.good_meal", true) => &[
                "存糧充足，心裡踏實。", "下一餐有著落了。", "吃飽才有力氣幹活。"],
            ("topic.good_meal", false) => &[
                "Stores are full; that settles the mind.",
                "Next meal is sorted.", "Fed people work better."],
            ("topic.direction", true) => &[
                "我現在專心在：{goal}", "先把「{goal}」做好再說。",
                "{goal}，這是我接下來的重點。"],
            ("topic.direction", false) => &[
                "My focus right now: {goal}", "First things first: {goal}",
                "{goal} -- that is my priority."],
            ("topic.commitment", true) => &[
                "說好的事要做到。", "承諾還沒兌現呢。", "答應人的事不能忘。"],
            ("topic.commitment", false) => &[
                "A promise is a promise.", "That commitment is still open.",
                "We keep our word here."],
            ("topic.construction", true) => &[
                "建築進度如何？", "小木屋蓋起來就舒服了。", "施工別停下來。"],
            ("topic.construction", false) => &[
                "How is the building going?",
                "A cabin would be cosy.", "Keep the work moving."],
            ("topic.friendship", true) => &[
                "{name}，跟你共事很安心。", "有你這樣的夥伴真好，{name}。",
                "{name}，謝謝你一直幫忙。"],
            ("topic.friendship", false) => &[
                "{name}, working with you feels safe.",
                "Glad you are here, {name}.", "Thanks for the help, {name}."],
            ("topic.tension", true) => &[
                "我們之間好像有點誤會。", "有些話想跟你說清楚。",
                "希望我們能好好相處。"],
            ("topic.tension", false) => &[
                "I think there is a misunderstanding between us.",
                "We should clear the air.", "I hope we can get along."],
            ("topic.season", true) => &[
                "季節在變了。", "這天氣適合幹活。", "作物要看季節種。"],
            ("topic.season", false) => &[
                "The season is turning.", "Fine weather for work.",
                "Crops follow the season."],
            ("topic.night", true) => &[
                "夜裡很安靜。", "該休息了。", "星星真亮。"],
            ("topic.night", false) => &[
                "Quiet night.", "Time to rest soon.", "Bright stars."],
            ("topic.work", true) => &[
                "手邊的工作還不少。", "一步一步來。", "今天也要把事情做完。"],
            ("topic.work", false) => &[
                "Plenty of work at hand.", "One step at a time.",
                "Let us finish today's work."],
            (_, true) => &[
                "舊世界啊……", "以前的日子回不去了。", "還記得舊世界嗎？"],
            (_, false) => &[
                "The old world...", "Those days are gone.",
                "Do you remember the old world?"],
        };
        let idx = ((self.tick / 37) as usize + pi) % variants.len();
        variants[idx].replace("{name}", &name).replace("{goal}", &goal)
    }

    fn record_speech(&mut self, pi: usize, listener_id: Option<u32>,
                     topic: &str, text: String, source: &str,
                     model: &str) {
        let pid = self.pawns[pi].id;
        self.pawns[pi].last_speech = Some(Speech {
            text: text.clone(), tick: self.tick,
            topic: topic.into(), source: source.into(), listener_id });
        self.pawns[pi].last_topic = topic.into();
        self.social_log.push(SocialLogEntry { tick: self.tick,
            pawn_id: pid, listener_id, topic: topic.into(), text,
            source: source.into(), model: model.into() });
        if self.social_log.len() > 100 {
            self.social_log.drain(..self.social_log.len() - 100);
        }
    }

    pub fn run(&mut self, ticks: u64) { for _ in 0..ticks { self.step(); } }

    /// FNV-1a hash of authoritative state; replay must reproduce it.
    pub fn state_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |b: u8| { h ^= b as u64; h = h.wrapping_mul(0x0000_0100_0000_01b3); };
        for t in &self.terrain { mix(t.code()); }
        for o in &self.objects { mix(o.map(|k| k.code()).unwrap_or(0)); }
        for z in &self.zones { mix(z.map(|k| k.code()).unwrap_or(0)); }
        for it in &self.items { for b in it.item.bytes() { mix(b); } for b in it.count.to_le_bytes() { mix(b); } for b in it.x.to_le_bytes() { mix(b); } for b in it.y.to_le_bytes() { mix(b); } }
        for p in &self.pawns {
            for b in p.x.to_le_bytes() { mix(b); }
            for b in p.y.to_le_bytes() { mix(b); }
            for b in ((p.hunger * 100.0) as i64).to_le_bytes() { mix(b); }
            for b in ((p.sleep * 100.0) as i64).to_le_bytes() { mix(b); }
            mix(p.alive as u8);
            for g in WORK_GROUPS { mix(p.work_priority(g)); }
            for h in &p.schedule { for b in h.bytes() { mix(b); } }
            if let Some((bx, by)) = p.bed {
                for b in bx.to_le_bytes() { mix(b); }
                for b in by.to_le_bytes() { mix(b); }
            }
            for b in p.outfit_policy.bytes() { mix(b); }
            for b in p.diet_policy.bytes() { mix(b); }
            if let Some((x1, y1, x2, y2)) = p.allowed_area {
                for v in [x1, y1, x2, y2] {
                    for b in v.to_le_bytes() { mix(b); }
                }
            }
            for q in &p.job_queue {
                for b in q.kind.bytes() { mix(b); }
                for b in q.x.to_le_bytes() { mix(b); }
                for b in q.y.to_le_bytes() { mix(b); }
            }
        }
        for d in &self.designations {
            for b in d.kind.bytes() { mix(b); }
            for b in d.x.to_le_bytes() { mix(b); }
            for b in d.y.to_le_bytes() { mix(b); }
        }
        for (k, st) in &self.object_state {
            for b in k.bytes() { mix(b); }
            for b in st.durability.to_le_bytes() { mix(b); }
            for b in st.quantity.to_le_bytes() { mix(b); }
            if let Some(m) = &st.material {
                for b in m.bytes() { mix(b); }
            }
        }
        for r in &self.resources {
            for b in r.durability.to_le_bytes() { mix(b); }
            for b in r.quantity.to_le_bytes() { mix(b); }
        }
        for &(x, y) in &self.demolish_orders {
            for b in x.to_le_bytes() { mix(b); }
            for b in y.to_le_bytes() { mix(b); }
        }
        for b in &self.bills {
            for byte in b.recipe_id.bytes() { mix(byte); }
            for byte in b.remaining.to_le_bytes() { mix(byte); }
            mix(b.suspended as u8);
        }
        for (k, v) in &self.growing_crop {
            for b in k.bytes() { mix(b); }
            for b in v.bytes() { mix(b); }
        }
        for c in &self.crops {
            for b in c.x.to_le_bytes() { mix(b); }
            for b in c.y.to_le_bytes() { mix(b); }
            for b in c.crop.bytes() { mix(b); }
            for b in ((c.growth * 10000.0) as i64).to_le_bytes() {
                mix(b);
            }
        }
        for b in self.tick.to_le_bytes() { mix(b); }
        h
    }

    /// Expected next leg after the current job target, for the target line:
    /// haul phase 0 -> stockpile, deliver phase 0 -> blueprint,
    /// producing actions (chop/gather/purify...) drop loose items that get
    /// hauled to the stockpile. Phase 1 already targets the destination.
    fn job_then(&self, j: &Job) -> serde_json::Value {
        let stockpile = self.nearest_stockpile((j.tx, j.ty))
            .map(|(x, y)| serde_json::json!({"x": x, "y": y, "kind": "stockpile"}))
            .unwrap_or(serde_json::Value::Null);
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

    fn zones_snapshot(&self) -> Vec<serde_json::Value> {
        let mut out = vec![];
        for (i, z) in self.zones.iter().enumerate() {
            let Some(z) = z else { continue };
            let (x, y) = ((i as i32) % self.w, (i as i32) / self.w);
            let plant = self.crop_at(x, y);
            out.push(serde_json::json!({
                "x": x, "y": y, "kind": z.code(),
                "crop": self.growing_crop.get(&format!("{x},{y}")),
                "fertility": self.fertility_at(x, y),
                "growth": plant.map(|c| c.growth),
                "plant_crop": plant.map(|c| c.crop.clone()),
                "mature": plant.map_or(false, |c| c.growth >= 1.0),
            }));
        }
        out
    }

    fn pawns_snapshot(&self) -> Vec<serde_json::Value> {
        self.pawns.iter().map(|p| serde_json::json!({
                "id": p.id, "name": p.name, "x": p.x, "y": p.y,
                "hunger": p.hunger, "sleep": p.sleep, "belonging": p.belonging, "entertainment": p.entertainment, "hygiene": p.hygiene, "safety": p.safety, "mood": p.mood, "alive": p.alive,
                "job": p.job.as_ref().map(|j| j.action_id.clone()),
                // expected-action target line (RimWorld-style): current leg + expected next leg
                "job_target": p.job.as_ref().map(|j| serde_json::json!({
                    "x": j.tx, "y": j.ty, "action": j.action_id, "phase": j.phase,
                    "via_direction": (p.direction.as_ref()
                        .and_then(|d| d.focus_action.as_ref())
                        .map_or(false, |a| a == &j.action_id)
                        || self.direction_chain(p).map_or(false,
                            |(step, _)| step == j.action_id))
                        && self.decisions.iter().rev()
                            .find(|d| d.pawn_id == p.id
                                && d.action_id == j.action_id)
                            .map_or(false, |d| d.direction_influence),
                    "direction_goal": p.direction.as_ref()
                        .map(|d| self.locale.tr(&d.goal_key)),
                    "carrying": j.carrying.as_ref().map(|(item, count)| serde_json::json!({"item": item, "count": count})),
                    "then": self.job_then(j),
                })),
                "species": p.attr.as_ref().map(|a| format!("{:?}", a.species)),
                "background": p.attr.as_ref().map(|a| a.background.clone()),
                "traits": p.attr.as_ref().map(|a| a.traits.clone()),
                "personality": p.attr.as_ref().map(|a| a.personality.summary()),
                "direction": p.direction.as_ref().map(|d| serde_json::json!({
                    "goal": self.locale.tr(&d.goal_key), "focus": d.focus_action,
                    "source": d.source, "set_tick": d.set_tick,
                    "rationale": d.rationale, "raw_summary": d.raw_summary,
                    "trigger": d.trigger, "model": d.model})),
                "direction_effect": self.direction_effect(p),
                "speech": p.last_speech.as_ref().filter(|sp|
                    self.tick.saturating_sub(sp.tick)
                        <= self.params.ai.speech_ttl_ticks),
                "knowledge": p.knowledge,
                "next_action": if p.job.is_none() { self.utility_choice(p) } else { None },
                "work_priorities": p.work_priorities,
                "schedule": p.schedule,
                "schedule_now": self.current_schedule(p),
                "bed": p.bed.map(|(x, y)|
                    serde_json::json!({"x": x, "y": y})),
                "outfit_policy": p.outfit_policy,
                "diet_policy": p.diet_policy,
                "allowed_area": p.allowed_area.map(|(x1, y1, x2, y2)|
                    serde_json::json!({"x1": x1, "y1": y1,
                        "x2": x2, "y2": y2})),
                "job_queue": p.job_queue,
                "player_affection": p.player_affection,
                "player_trust": p.player_trust,
                "comm_coverage": self.comm_coverage(p),
                "skills": p.attr.as_ref().map(|a| a.skills.iter()
                    .map(|(k, v)| (k.clone(), serde_json::json!({"level": v.level, "passion": v.passion})))
                    .collect::<std::collections::BTreeMap<_, _>>()),
            }))
        .collect()
    }

    /// Batched snapshot for the Godot client (spec ch.4A: diff/snapshot, no per-entity calls).
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "tick": self.tick, "w": self.w, "h": self.h,
            "time": {"day": self.tick / self.params.daynight.ticks_per_day + 1,
                "hour": self.hour_of_day(), "phase": self.day_phase(),
                "daylight": self.daylight(), "is_night": self.is_night()},
            // legacy derived single-code view (object > zone > grass)
            "tiles": (0..self.h).flat_map(|y| (0..self.w)
                .map(move |x| self.legacy_code(x, y))).collect::<Vec<_>>(),
            // three layers: terrain codes per cell, object entities, zones
            "terrain": self.terrain.iter().map(|t| t.code()).collect::<Vec<_>>(),
            "zones": self.zones_snapshot(),
            "crops": self.crops,
            "crop_defs": crop_defs(),
            "season": {"name": self.season(),
                "day": self.day_of_season(),
                "days_per_season":
                    self.params.agriculture.days_per_season},
            "objects": self.objects.iter().enumerate()
                .filter_map(|(i, o)| o.map(|k| (i, k)))
                .map(|(i, k)| {
                    let (x, y) = ((i as i32) % self.w, (i as i32) / self.w);
                    let st = self.object_state_at(x, y);
                    serde_json::json!({"x": x, "y": y, "kind": k.code(),
                        "durability": st.map(|s| s.durability),
                        "max_durability": st.map(|s| s.max_durability),
                        "quantity": st.map(|s| s.quantity),
                        "yield_item": st.and_then(|s| s.yield_item.clone()),
                        "yield_count": st.map(|s| s.yield_count),
                        "material": st.and_then(|s| s.material.clone()),
                        "bed_owner": self.pawns.iter()
                            .find(|q| q.alive && q.bed == Some((x, y)))
                            .map(|q| q.id),
                        "regrow_in": st.and_then(|s| s.regrow_at)
                            .map(|t| t.saturating_sub(self.tick))})
                }).collect::<Vec<_>>(),
            "resources": self.resources,
            "water": {"raw": self.stock_of("raw_water"),
                "clean": self.stock_of("clean_water"),
                "clean_target":
                    self.params.production.clean_water_target,
                "fetch_yield": self.params.water.fetch_yield,
                "river_cells": self.terrain.iter().filter(|t|
                    matches!(t, Terrain::ShallowWater
                             | Terrain::DeepWater)).count(),
                "wells": self.objects.iter()
                    .filter(|o| **o == Some(ObjKind::Well)).count()},
            "stock": self.stock_map(),
            "pawns": self.pawns_snapshot(),
            "research": {"points": self.research_points, "current": self.current_tech, "unlocked": self.unlocked_tech},
            "power": {"stored": self.power_stored, "gen": self.power_gen, "use": self.power_use, "cap": 200},
            "commitments": self.commitments,
            "decisions": self.decisions.iter().rev().take(12).collect::<Vec<_>>(),
            "items": self.items, "blueprints": self.blueprints,
            "blueprint_groups": self.blueprint_groups(),
            "prefabs": prefab_defs(), "blueprint_defs": blueprint_defs(),
            "rooms": self.rooms(),
            "bills": self.bills.iter().map(|b| serde_json::json!({
                "id": b.id, "recipe_id": b.recipe_id, "mode": b.mode,
                "amount": b.amount, "remaining": b.remaining,
                "done_count": b.done_count, "suspended": b.suspended, "auto": b.auto,
                "station": recipe_def(&b.recipe_id).map(|r| r.station),
                "blocked": self.bill_blocked(b),
                "active": self.pawns.iter().any(|p| p.job.as_ref()
                    .map_or(false, |j| j.bill_id == Some(b.id))),
            })).collect::<Vec<_>>(),
            "recipes": recipe_defs(),
            "material_alerts": self.material_alerts(),
            "zone_alerts": self.zone_alerts(),
            "demolish_orders": self.demolish_orders.iter()
                .map(|&(x, y)| serde_json::json!({"x": x, "y": y}))
                .collect::<Vec<_>>(),
            // unified designation view: chop/gather/mine/haul +
            // demolish orders + pending blueprints as build
            "designations": self.designations.iter()
                .map(|d| serde_json::json!({"id": d.id, "kind": d.kind,
                    "x": d.x, "y": d.y, "stack_id": d.stack_id}))
                .chain(self.demolish_orders.iter().map(|&(x, y)|
                    serde_json::json!({"kind": "demolish", "x": x, "y": y})))
                .chain(self.blueprints.iter().filter(|b| !b.done)
                    .map(|b| serde_json::json!({"kind": "build",
                        "x": b.x, "y": b.y, "structure": b.structure})))
                .collect::<Vec<_>>(),
            "work_groups": WORK_GROUPS,
            "social_log": self.social_log.iter().rev().take(30)
                .collect::<Vec<_>>(),
            "player_dialogue": self.player_dialogue.iter().rev()
                .take(60).collect::<Vec<_>>(),
            "player_commitments": self.player_commitments,
            "ai": self.ai_snapshot(),
            "events": self.events.iter().rev().take(12).map(|e| self.render_event(e)).collect::<Vec<_>>(),
        })
    }

    fn ai_snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "config": {"enabled": self.ai_config.enabled,
                "endpoint": self.ai_config.endpoint,
                "model": self.ai_config.model,
                "timeout_ms": self.ai_config.timeout_ms,
                "temperature": self.ai_config.temperature,
                "has_api_key": !self.ai_config.api_key.is_empty()},
            "pending": self.ai_requests.len(),
            "requests": self.ai_requests.iter()
                .filter(|r| r.status == "queued")
                .map(|r| { let pl = self.ai_payload(r);
                    serde_json::json!({"id": r.id, "pawn_id": r.pawn_id,
                        "kind": r.kind,
                        "reason": r.reason, "detail": r.detail,
                        "messages": pl.messages,
                        "valid_actions": pl.valid_actions}) })
                .collect::<Vec<_>>(),
            "audit": self.ai_audit.iter().rev().take(12)
                .collect::<Vec<_>>(),
        })
    }

    /// Semantic observation for L3, bounded by what THIS pawn knows:
    /// own body/needs, personality, skills, personally-known topics,
    /// last-seen stock (known_stock, never global truth), commitments
    /// it is party to, and settlers currently nearby. Global stock,
    /// other pawns' needs and unwitnessed events are NOT included.
    pub fn observation(&self, pawn_id: u32) -> serde_json::Value {
        let Some(p) = self.pawns.iter().find(|q| q.id == pawn_id)
            else { return serde_json::json!({}) };
        let nearby: Vec<serde_json::Value> = self.pawns.iter()
            .filter(|q| q.alive && q.id != pawn_id
                && (q.x - p.x).abs() + (q.y - p.y).abs()
                    <= self.params.needs.social_radius * 3)
            .map(|q| { let r = self.rel(pawn_id, q.id);
                serde_json::json!({"name": q.name,
                    "affection": r.affection, "trust": r.trust,
                    "respect": r.respect, "fear": r.fear,
                    "debt": r.debt, "intimacy": r.intimacy}) })
            .collect();
        let commitments: Vec<serde_json::Value> = self.commitments.iter()
            .filter(|c| c.promiser == pawn_id || c.promisee == pawn_id)
            .map(|c| serde_json::json!({
                "role": if c.promiser == pawn_id { "promiser" } else { "promisee" },
                "action": c.action_id,
                "deadline_tick": c.deadline_tick,
                "status": format!("{:?}", c.status)}))
            .collect();
        serde_json::json!({
            "tick": self.tick,
            "time": {"day": self.tick / self.params.daynight.ticks_per_day + 1,
                "hour": self.hour_of_day(), "phase": self.day_phase(),
                "season": self.season()},
            "pawn": {"id": p.id, "name": p.name,
                "species": p.attr.as_ref().map(|a| format!("{:?}", a.species)),
                "background": p.attr.as_ref().map(|a| a.background.clone()),
                "needs": {"hunger": p.hunger, "sleep": p.sleep,
                    "belonging": p.belonging,
                    "entertainment": p.entertainment,
                    "hygiene": p.hygiene, "safety": p.safety,
                    "mood": p.mood},
                "personality": p.attr.as_ref().map(|a| serde_json::json!({
                    "summary": a.personality.summary(),
                    "extraversion": a.personality.extraversion,
                    "bravery": a.personality.bravery,
                    "diligence": a.personality.diligence,
                    "compassion": a.personality.compassion,
                    "caution": a.personality.caution,
                    "curiosity": a.personality.curiosity})),
                "traits": p.attr.as_ref().map(|a| a.traits.clone()),
                "skills": p.attr.as_ref().map(|a| a.skills.iter()
                    .map(|(k, v)| (k.clone(), v.level))
                    .collect::<BTreeMap<_, _>>()),
                "current_job": p.job.as_ref().map(|j| j.action_id.clone()),
                "current_direction": p.direction.as_ref().map(|d|
                    serde_json::json!({"goal": self.locale.tr(&d.goal_key),
                        "focus": d.focus_action, "source": d.source})),
                "work_priorities": p.work_priorities,
                "schedule_now": self.current_schedule(p)},
            // knowledge boundary: last-seen stock only
            "known_stock": p.known_stock,
            "knowledge_topics": p.knowledge.iter()
                .map(|k| self.locale.tr(k)).collect::<Vec<_>>(),
            "nearby_settlers": nearby,
            "my_commitments": commitments,
            "player_commander": {"affection": p.player_affection,
                "trust": p.player_trust,
                "comm_coverage": self.comm_coverage(p)},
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

    fn seed_stock(sim: &mut Sim) { sim.spawn_item("food", 12, 50, 50); sim.spawn_item("wood", 6, 50, 50); sim.spawn_item("raw_water", 10, 50, 50); sim.spawn_item("clean_water", 12, 50, 50); sim.spawn_item("parts", 5, 50, 50); }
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
    fn night_schedule_sends_pawns_to_bed() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.load_mod_actions(WORKSHOP).unwrap();
        // noon (tick 1800): sleep 40 is above the daytime threshold (25)
        sim.tick = 1800;
        sim.pawns[0].sleep = 40.0; sim.pawns[0].hunger = 90.0;
        sim.pawns[0].belonging = 90.0; sim.pawns[0].entertainment = 90.0;
        sim.pawns[0].hygiene = 90.0; sim.pawns[0].mood = 90.0;
        assert_ne!(sim.utility_choice(&sim.pawns[0].clone()).as_deref(),
                   Some("core:sleep"), "daytime: no forced sleep at 40");
        assert_eq!(sim.day_phase(), "day");
        assert!(sim.daylight() > 0.99, "noon daylight peak");
        // 23:00 (tick 3450): same sleep value now means bedtime
        sim.tick = 3450;
        assert!(sim.is_night());
        assert_eq!(sim.utility_choice(&sim.pawns[0].clone()).as_deref(),
                   Some("core:sleep"), "night: raised threshold sends pawn to bed");
        assert_eq!(sim.daylight(), 0.0);
        let snap = sim.snapshot();
        assert_eq!(snap["time"]["phase"], "night");
        assert_eq!(snap["time"]["is_night"], true);
        // night owl keeps a shifted schedule (preset applied at
        // character load / generation; schedule drives bedtime now)
        sim.pawns[0].attr.as_mut().unwrap().traits.push("night_owl".into());
        sim.set_schedule_preset(0, "night_owl").unwrap();
        assert_ne!(sim.utility_choice(&sim.pawns[0].clone()).as_deref(),
                   Some("core:sleep"), "night owl exempt");
        // dawn/dusk phases for client colour temperature
        sim.tick = 975; assert_eq!(sim.day_phase(), "dawn");   // 06:30
        sim.tick = 2775; assert_eq!(sim.day_phase(), "dusk");  // 18:30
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
        // isolate construction from the opening survival chain
        sim.spawn_item("clean_water", 12, 50, 50);
        sim.spawn_item("food", 18, 50, 50);
        sim.place_blueprint("wall", 20, 20).unwrap();
        sim.run(2000);
        assert!(sim.blueprints[0].done, "blueprint not built; events: {:?}",
            sim.events.iter().map(|e| &e.kind).collect::<Vec<_>>());
        assert_eq!(sim.object_at(20, 20), Some(ObjKind::Wall));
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

    /// One-shot mock OpenAI-compatible server: captures the request,
    /// replies with the given body (optionally after a delay).
    fn mock_ai_server(body: String, delay_ms: u64)
        -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = vec![0u8; 65536];
                let n = stream.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).to_string());
                if delay_ms > 0 {
                    std::thread::sleep(
                        std::time::Duration::from_millis(delay_ms));
                }
                let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: \
                    application/json\r\nContent-Length: {}\r\n\
                    Connection: close\r\n\r\n{}", body.len(), body);
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (format!("http://127.0.0.1:{port}/v1"), rx)
    }

    #[test]
    fn ai_provider_http_roundtrip_and_intent_validation() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.locale = Locale::new("zh-Hant");
        let content = "```json\n{\"goal\":\"先囤木材蓋屋\",\
            \"focus_action\":\"core:chop\",\"rationale\":\"木材不足\"}\n```";
        let body = serde_json::json!({"choices": [{"message":
            {"content": content}}]}).to_string();
        let (endpoint, rx) = mock_ai_server(body, 0);
        let provider = OpenAiCompatibleProvider::new(AiConfig {
            enabled: true, endpoint, model: "local-test".into(),
            api_key: "secret-key".into(), timeout_ms: 5_000,
            temperature: 0.2 });
        sim.apply_l3_direction(0, &provider).unwrap();
        let d = sim.pawns[0].direction.as_ref().unwrap();
        assert_eq!(d.goal_key, "先囤木材蓋屋");
        assert_eq!(d.focus_action.as_deref(), Some("core:chop"));
        assert_eq!(d.rationale, "木材不足");
        assert!(d.raw_summary.contains("core:chop"));
        assert_eq!(sim.ai_audit.last().unwrap().status, "ok");
        let req = rx.recv().unwrap();
        assert!(req.starts_with("POST /v1/chat/completions"), "{req}");
        assert!(req.contains("Authorization: Bearer secret-key"));
        assert!(req.contains("\"model\":\"local-test\""));
        assert!(req.contains("繁體中文"), "prompt must be player language");
        // invalid focus action -> rejected by parser
        assert!(parse_ai_direction(
            "{\"goal\":\"x\",\"focus_action\":\"core:nope\"}",
            &sim.registry.ids()).is_err());
        assert!(parse_ai_direction("no json here",
            &sim.registry.ids()).is_err());
    }

    #[test]
    fn ai_timeout_and_bad_reply_fall_back_to_mock() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        // slow server vs 1s timeout -> fallback direction + audit
        let (endpoint, _rx) = mock_ai_server("{}".into(), 2_500);
        let provider = OpenAiCompatibleProvider::new(AiConfig {
            enabled: true, endpoint, model: "slow".into(),
            api_key: String::new(), timeout_ms: 1_000,
            temperature: 0.7 });
        sim.apply_l3_direction(0, &provider).unwrap();
        assert!(sim.pawns[0].direction.is_some(),
            "fallback must leave a usable direction");
        let audit = sim.ai_audit.last().unwrap();
        assert_eq!(audit.status, "fallback");
        assert!(!audit.error.is_empty());
        assert!(sim.has_event("ai_fallback", None));
        // queued-result path: garbage content also falls back
        sim.set_ai_config(AiConfig { enabled: true,
            model: "m".into(), ..Default::default() }).unwrap();
        assert_eq!(sim.queue_ai_manual(Some(1)), 1);
        let id = sim.ai_requests[0].id;
        sim.apply_ai_result(id, Ok("not json"), "m").unwrap();
        assert_eq!(sim.ai_audit.last().unwrap().status, "fallback");
        assert!(sim.ai_requests.is_empty());
    }

    #[test]
    fn ai_triggers_queue_and_observation_is_knowledge_bounded() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.spawn_item("food", 99, 50, 50); // global truth
        sim.pawns[0].known_stock.clear();
        sim.pawns[0].known_stock.insert("food".into(), 3);
        let obs = sim.observation(0);
        assert_eq!(obs["known_stock"]["food"], 3,
            "observation must use last-seen stock, not global");
        assert!(obs.get("stock").is_none());
        sim.set_ai_config(AiConfig { enabled: true,
            model: "m".into(), api_key: "never-leak".into(),
            ..Default::default() }).unwrap();
        // manual
        assert_eq!(sim.queue_ai_manual(Some(0)), 1);
        assert_eq!(sim.queue_ai_manual(Some(0)), 0, "dedup pending");
        // mood breakdown via event wiring
        sim.emit("mood_critical", Some(1), &[]);
        // commitment due soon (swept in step)
        sim.propose_commitment(2, 3, "core:chop", 100).unwrap();
        // morning: jump to just before 07:00 next day and step over
        sim.tick = 3600 + 1050;
        sim.step();
        let reasons: Vec<&str> = sim.ai_requests.iter()
            .map(|r| r.reason.as_str()).collect();
        for want in ["manual", "mood_breakdown", "commitment", "morning"] {
            assert!(reasons.contains(&want),
                "missing trigger {want}: {reasons:?}");
        }
        // major event: tech unlock queues everyone (cooldown permitting)
        sim.ai_requests.clear(); sim.ai_last_trigger.clear();
        sim.emit("tech_unlocked", None, &[]);
        assert!(sim.ai_requests.iter()
            .all(|r| r.reason == "major_event"));
        assert!(!sim.ai_requests.is_empty());
        // api_key never in snapshot or save
        assert!(!sim.snapshot().to_string().contains("never-leak"));
        assert!(!sim.save_json().contains("never-leak"));
        assert_eq!(sim.snapshot()["ai"]["config"]["has_api_key"], true);
    }

    #[test]
    fn direction_visibly_changes_work_distribution() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        // stock already past the plain production targets: the old
        // satiation rule made direction do nothing from here
        sim.spawn_item("food", 20, 50, 50);
        sim.spawn_item("wood", 15, 50, 50);
        for p in &mut sim.pawns {
            p.schedule = schedule_preset("anything").unwrap();
            p.hunger = 95.0; p.sleep = 95.0;
            p.belonging = 30.0; // below socialize threshold
            p.entertainment = 80.0; p.hygiene = 80.0; p.safety = 80.0;
        }
        sim.set_direction(0, "direction.chop",
            Some("core:chop".into()), "l3").unwrap();
        // direction beats non-critical belonging need
        let (action, via, _) = sim.utility_choice_ex(&sim.pawns[0].clone())
            .unwrap();
        assert_eq!(action, "core:chop");
        assert!(via, "choice must be marked direction-driven");
        assert_eq!(sim.direction_effect(&sim.pawns[0])["status"],
            "active");
        assert_eq!(sim.direction_effect(&sim.pawns[0])["target_stock"],
            48); // wood_target 12 x multiplier 4
        // survival still wins
        sim.pawns[0].sleep = 5.0;
        assert_eq!(sim.utility_choice(&sim.pawns[0].clone()).as_deref(),
            Some("core:sleep"));
        assert_eq!(sim.direction_effect(&sim.pawns[0])["status"],
            "need_override");
        sim.pawns[0].sleep = 95.0;
        // satiated only at the multiplied target
        sim.spawn_item("wood", 40, 50, 50);
        assert_eq!(sim.direction_effect(&sim.pawns[0])["status"],
            "satiated");
        // distribution: directed pawn chops repeatedly, audit marks it
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.spawn_item("food", 30, 50, 50);
        sim.spawn_item("wood", 15, 50, 50);
        for p in &mut sim.pawns {
            p.schedule = schedule_preset("anything").unwrap();
            p.hunger = 95.0; p.sleep = 95.0; p.belonging = 80.0;
            p.entertainment = 80.0; p.hygiene = 80.0; p.safety = 80.0;
        }
        sim.set_direction(0, "direction.chop",
            Some("core:chop".into()), "l3").unwrap();
        sim.run(1500);
        let directed = sim.decisions.iter().filter(|d|
            d.pawn_id == 0 && d.direction_influence
            && d.action_id == "core:chop").count();
        assert!(directed >= 3,
            "direction should drive repeated chopping, got {directed}: {:?}",
            sim.decisions.iter().filter(|d| d.pawn_id == 0)
                .map(|d| (&d.action_id, &d.decided_by))
                .collect::<Vec<_>>());
        let snap = sim.snapshot();
        assert_eq!(snap["pawns"][0]["direction_effect"]["focus"],
            "core:chop");
    }

    #[test]
    fn ai_chat_line_replaces_template_and_throttles() {
        let mut sim = Sim::new(42);
        sim.locale = Locale::new("zh-Hant");
        sim.set_ai_config(AiConfig { enabled: true,
            model: "mock-model".into(), ..Default::default() }).unwrap();
        sim.params.ai.chat_probability = 1.0;
        sim.socialize_completed(0);
        // template line spoken immediately (non-blocking)
        let sp = sim.pawns[0].last_speech.clone().unwrap();
        assert_eq!(sp.source, "template");
        assert!(!sp.text.is_empty());
        assert_eq!(sim.social_log.len(), 1);
        // chat request queued with topic + listener
        let req = sim.ai_requests.iter()
            .find(|r| r.kind == "chat").expect("chat queued").clone();
        assert_eq!(req.topic, sp.topic);
        let payload = sim.ai_payload(&req);
        assert_eq!(payload.kind, "chat");
        let prompt = payload.messages[1]["content"].as_str().unwrap();
        assert!(prompt.contains("話題"), "{prompt}");
        // cooldown: immediate second socialize queues no new chat
        sim.ai_requests.clear();
        sim.socialize_completed(0);
        assert!(sim.ai_requests.iter().all(|r| r.kind != "chat"),
            "cooldown must throttle chat requests");
        // AI line replaces bubble + log + audit
        sim.pawns[0].last_chat_tick = 0;
        sim.socialize_completed(0);
        let req = sim.ai_requests.iter()
            .find(|r| r.kind == "chat").unwrap().clone();
        sim.apply_ai_result(req.id,
            Ok("「今天的漿果真甜，你也嚐嚐。」"), "mock-model").unwrap();
        let sp = sim.pawns[0].last_speech.clone().unwrap();
        assert_eq!(sp.source, "ai");
        assert_eq!(sp.text, "今天的漿果真甜，你也嚐嚐。");
        assert!(sim.social_log.iter().any(|e| e.source == "ai"
            && e.model == "mock-model"));
        assert_eq!(sim.ai_audit.last().unwrap().status, "ok");
        assert_eq!(sim.ai_audit.last().unwrap().reason, "socialize");
        let snap = sim.snapshot();
        assert_eq!(snap["pawns"][0]["speech"]["source"], "ai");
        assert!(!snap["social_log"].as_array().unwrap().is_empty());
        // failure keeps the template line, audits fallback
        sim.pawns[0].last_chat_tick = 0;
        sim.socialize_completed(0);
        let req = sim.ai_requests.iter()
            .find(|r| r.kind == "chat").unwrap().clone();
        let before = sim.pawns[0].last_speech.clone().unwrap();
        sim.apply_ai_result(req.id, Err("timeout"), "mock-model")
            .unwrap();
        assert_eq!(sim.pawns[0].last_speech.clone().unwrap().text,
            before.text);
        assert_eq!(sim.ai_audit.last().unwrap().status, "fallback");
        // direction requests outrank chat in the host queue
        sim.queue_ai_manual(Some(1));
        sim.pawns[0].last_chat_tick = 0;
        sim.queue_ai_chat(0, Some(1), "topic.work");
        let taken = sim.take_ai_requests(1);
        assert_eq!(taken[0].kind, "direction");
    }

    #[test]
    fn social_topics_are_diverse_and_never_repeat_back_to_back() {
        let mut sim = Sim::new(7);
        sim.spawn_item("clean_water", 12, 50, 50);
        sim.spawn_item("food", 18, 50, 50);
        sim.locale = Locale::new("zh-Hant");
        let mut topics = vec![];
        for i in 0..40 {
            // rotate the pawn's situation so the pool shifts
            let p = &mut sim.pawns[0];
            p.hunger = if i % 3 == 0 { 30.0 } else { 90.0 };
            p.sleep = if i % 4 == 0 { 30.0 } else { 90.0 };
            p.mood = if i % 5 == 0 { 30.0 } else { 85.0 };
            p.belonging = if i % 6 == 0 { 25.0 } else { 80.0 };
            p.entertainment = if i % 7 == 0 { 25.0 } else { 80.0 };
            sim.tick += 61;
            sim.socialize_completed(0);
            topics.push(sim.pawns[0].last_topic.clone());
        }
        let distinct: std::collections::BTreeSet<_> =
            topics.iter().collect();
        assert!(distinct.len() >= 5,
            "topic pool too narrow: {distinct:?}");
        assert!(topics.windows(2).all(|w| w[0] != w[1]),
            "back-to-back repeat: {topics:?}");
        let old_world = topics.iter()
            .filter(|t| *t == "topic.old_world").count();
        assert!(old_world <= 8,
            "old world dominates: {old_world}/40 {topics:?}");
        // template lines vary too
        let lines: std::collections::BTreeSet<_> = sim.social_log
            .iter().map(|e| &e.text).collect();
        assert!(lines.len() >= 8, "lines too repetitive: {lines:?}");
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
        sim.spawn_item("clean_water", 12, 50, 50);
        sim.spawn_item("food", 18, 50, 50);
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
        sim.spawn_item("clean_water", 12, 50, 50);
        sim.spawn_item("food", 18, 50, 50);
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
    fn zero_stock_demo_gathers_and_chops_into_stockpile() {
        // Regression: initial stock 0 + all 8 pawns given L3 gather
        // direction used to pile onto the one bush by the stockpile and
        // gather it forever (no depletion, direction never satiated),
        // so wood never arrived. Food AND wood must reach the stockpile,
        // and harvest targets must be spread across pawns.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.load_characters(include_str!("../../mods/characters/characters.json")).unwrap();
        for i in 0..8 { sim.apply_l3_direction(i, &MockL3).unwrap(); }
        assert_eq!(sim.stock_of("food"), 0);
        assert_eq!(sim.stock_of("wood"), 0);
        sim.step();
        let targets: Vec<(i32, i32)> = sim.pawns.iter()
            .filter_map(|p| p.job.as_ref())
            .filter(|j| j.action_id == "core:gather" || j.action_id == "core:chop")
            .map(|j| (j.tx, j.ty)).collect();
        let mut uniq = targets.clone(); uniq.sort(); uniq.dedup();
        assert_eq!(targets.len(), uniq.len(),
            "harvest targets must not be shared: {targets:?}");
        assert!(targets.len() >= 4, "pawns should be harvesting: {targets:?}");
        let mut food_at_stockpile = 0; let mut wood_at_stockpile = 0;
        for _ in 0..900 {
            sim.step();
            let at = |item: &str| sim.items.iter()
                .filter(|i| i.item == item && (i.x, i.y) == (50, 50))
                .map(|i| i.count).sum::<i64>();
            food_at_stockpile = food_at_stockpile.max(at("food"));
            wood_at_stockpile = wood_at_stockpile.max(at("wood"));
            if food_at_stockpile > 0 && wood_at_stockpile > 0 { break; }
        }
        assert!(food_at_stockpile > 0, "food never reached stockpile; stock={:?}", sim.stock_map());
        assert!(wood_at_stockpile > 0, "wood never reached stockpile; stock={:?}", sim.stock_map());
    }

    #[test]
    fn berry_bush_depletes_and_regrows_trees_yield_wood() {
        let mut sim = Sim::new(42);
        // snapshot carries durability/quantity/yield for objects + minerals
        let snap = sim.snapshot();
        let tree = snap["objects"].as_array().unwrap().iter()
            .find(|o| o["kind"] == 1).unwrap().clone();
        assert_eq!(tree["yield_item"], "wood", "trees yield no food");
        assert_eq!(tree["yield_count"], 3);
        let berry = snap["objects"].as_array().unwrap().iter()
            .find(|o| o["kind"] == 17).unwrap().clone();
        assert_eq!(berry["durability"], 3);
        assert_eq!(berry["quantity"], 3);
        assert_eq!(berry["yield_item"], "food");
        assert_eq!(berry["yield_count"], 2);
        let resources = snap["resources"].as_array().unwrap();
        assert_eq!(resources.len(), 80);
        let stone: Vec<_> = resources.iter()
            .filter(|r| r["kind"] == "stone").collect();
        assert_eq!(stone.len(), 24, "plenty of stone nodes");
        assert!(stone.iter().all(|r| r["quantity"] == 8
            && r["yield_item"] == "stone" && r["yield_count"] == 2));
        assert!(stone.iter().filter(|r|
            (r["x"].as_f64().unwrap() - 50.0).abs() <= 9.0
            && (r["y"].as_f64().unwrap() - 50.0).abs() <= 9.0).count() >= 4,
            "guaranteed stone near camp");
        // deplete a berry bush: regrow restores charges
        let (tx, ty) = (0..100).flat_map(|y| (0..100).map(move |x| (x, y)))
            .find(|&(x, y)| sim.object_at(x, y) == Some(ObjKind::BerryBush)).unwrap();
        {
            let st = sim.object_state.get_mut(&format!("{tx},{ty}")).unwrap();
            st.quantity = 0; st.durability = 0; st.regrow_at = Some(sim.tick + 5);
        }
        sim.run(6);
        let st = sim.object_state_at(tx, ty).expect("bush must regrow, not vanish");
        assert_eq!(st.quantity, 3);
        assert_eq!(st.durability, 3);
        assert!(st.regrow_at.is_none());
    }

    #[test]
    fn gather_only_berry_bush_and_stone_chain() {
        let mut sim = Sim::new(42);
        let berries = (0..100i32).flat_map(|y| (0..100i32).map(move |x| (x, y)))
            .filter(|&(x, y)| sim.object_at(x, y) == Some(ObjKind::BerryBush))
            .count();
        assert!(berries >= 120, "enough berry bushes: {berries}");
        let near = (0..100i32).flat_map(|y| (0..100i32).map(move |x| (x, y)))
            .filter(|&(x, y)| (x - 50).abs() <= 6 && (y - 50).abs() <= 6
                && sim.object_at(x, y) == Some(ObjKind::BerryBush)).count();
        assert!(near >= 8, "guaranteed berry ring near camp: {near}");
        // gather designation/intent on a tree is rejected
        let (tx, ty) = (0..100i32).flat_map(|y| (0..100i32).map(move |x| (x, y)))
            .find(|&(x, y)| sim.object_at(x, y) == Some(ObjKind::Tree)).unwrap();
        assert!(sim.designate("gather", tx, ty).is_err(),
            "no gathering food from trees");
        assert!(sim.designate("chop", tx, ty).is_ok());
        // stone chain: designate nearest stone, mine it, cut blocks
        let node = sim.resources.iter().filter(|r| r.kind == "stone")
            .min_by_key(|r| ((r.x - 50.0).abs() + (r.y - 50.0).abs()) as i32)
            .cloned().unwrap();
        let (nx, ny) = (node.x.floor() as i32, node.y.floor() as i32);
        assert!(sim.object_at(nx, ny).is_none(),
            "stone node visible, not hidden under a tree");
        sim.designate("mine", nx, ny).unwrap();
        for _ in 0..4000 {
            sim.run(1);
            if sim.stock_of("stone") >= 2 { break; }
        }
        assert!(sim.stock_of("stone") >= 2,
            "mined stone in stock: {:?}", sim.stock_map());
        sim.add_bill("cut_stone_block", "count", 1).unwrap();
        for _ in 0..4000 {
            sim.run(1);
            if sim.stock_of("stone_block") >= 1 { break; }
        }
        assert!(sim.stock_of("stone_block") >= 1,
            "stone cut into blocks: {:?}", sim.stock_map());
    }

    #[test]
    fn sleep_on_bed_cell_and_no_standing_on_wall_blueprint() {
        let mut sim = Sim::new(7);
        // sleeper ends ON the bed cell (sprite/collision/anchor agree)
        sim.pawns[0].x = 48; sim.pawns[0].y = 49;
        sim.pawns[0].sleep = 10.0;
        sim.submit_intent(Intent { pawn_id: 0,
            action_id: "core:sleep".into(),
            params: serde_json::json!({"x": 48, "y": 48}),
            source: "player".into() }).unwrap();
        sim.run(3);
        assert_eq!((sim.pawns[0].x, sim.pawns[0].y), (48, 48),
            "sleeper on the bed tile");
        // builder standing on a wall blueprint cell steps off it
        let mut sim2 = Sim::new(7);
        sim2.set_object(55, 50, None);
        sim2.spawn_item("wood", 4, 50, 50);
        let bid = sim2.place_blueprint("wall_wood", 55, 50).unwrap();
        sim2.blueprints[bid as usize].delivered
            .insert("wood".into(), 2);
        sim2.pawns[0].x = 55; sim2.pawns[0].y = 50;
        sim2.order_build(0, 55, 50).unwrap();
        sim2.run(2);
        assert_ne!((sim2.pawns[0].x, sim2.pawns[0].y), (55, 50),
            "builder stepped off the wall blueprint cell");
        for _ in 0..2000 {
            sim2.run(1);
            if sim2.object_at(55, 50) == Some(ObjKind::Wall) { break; }
            assert_ne!((sim2.pawns[0].x, sim2.pawns[0].y), (55, 50),
                "never works standing inside the wall cell");
        }
        assert_eq!(sim2.object_at(55, 50), Some(ObjKind::Wall));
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
    fn layers_wall_and_floor_are_independent() {
        // Floor blueprint -> wall blueprint on the same cell -> demolish:
        // the floor (terrain) must survive both the wall and its removal.
        let mut sim = Sim::new(9);
        sim.set_object(20, 20, None);
        sim.set_terrain(20, 20, Terrain::Grass);
        sim.spawn_item("wood", 10, 50, 50);
        sim.place_blueprint("floor", 20, 20).unwrap();
        for _ in 0..3000 { sim.step(); if sim.blueprints[0].done { break; } }
        assert!(sim.blueprints[0].done, "floor blueprint not built");
        assert_eq!(sim.terrain_at(20, 20), Terrain::Floor);
        assert_eq!(sim.object_at(20, 20), None);
        assert!((sim.move_cost_at(20, 20).unwrap() - 0.9).abs() < 0.001);
        // wall on top of the floor: object layer, terrain untouched
        sim.place_blueprint("wall", 20, 20).unwrap();
        for _ in 0..3000 { sim.step(); if sim.blueprints[1].done { break; } }
        assert!(sim.blueprints[1].done, "wall blueprint not built");
        assert_eq!(sim.object_at(20, 20), Some(ObjKind::Wall));
        assert_eq!(sim.terrain_at(20, 20), Terrain::Floor,
            "building a wall must not erase the floor");
        assert_eq!(sim.move_cost_at(20, 20), None, "wall impassable on any terrain");
        // demolish: wall goes, floor remains and is walkable again
        sim.auto_l2 = false;
        for p in &mut sim.pawns { p.job = None; }
        sim.submit_intent(Intent { pawn_id: 0, action_id: "core:demolish".into(),
            params: serde_json::json!({}), source: "player".into() }).unwrap();
        sim.run(600);
        assert_eq!(sim.object_at(20, 20), None, "wall not demolished");
        assert_eq!(sim.terrain_at(20, 20), Terrain::Floor,
            "demolishing a wall must keep the floor");
        assert!((sim.move_cost_at(20, 20).unwrap() - 0.9).abs() < 0.001);
        // movement cost = terrain x object factor
        sim.set_terrain(21, 20, Terrain::Road);
        sim.set_object(21, 20, Some(ObjKind::Tree));
        assert!((sim.move_cost_at(21, 20).unwrap() - 0.75 * 1.5).abs() < 0.001);
        sim.set_zone(21, 20, Some(ZoneKind::Stockpile));
        assert_eq!(sim.terrain_at(21, 20), Terrain::Road);
        assert_eq!(sim.object_at(21, 20), Some(ObjKind::Tree),
            "zone designation must not disturb terrain/object layers");
    }

    #[test]
    fn construction_blueprint_is_exclusive() {
        // One pawn per blueprint (deliver or build); two blueprints may
        // still progress in parallel.
        let mut sim = Sim::new(9);
        sim.set_object(20, 20, None);
        sim.set_object(24, 20, None);
        sim.spawn_item("wood", 20, 50, 50);
        sim.place_blueprint("wall", 20, 20).unwrap();
        sim.place_blueprint("wall", 24, 20).unwrap();
        for _ in 0..4000 {
            sim.step();
            for bid in [0u32, 1] {
                let n = sim.pawns.iter().filter(|p| p.job.as_ref()
                    .map_or(false, |j| j.blueprint_id == Some(bid))).count();
                assert!(n <= 1, "blueprint {bid} claimed by {n} pawns at tick {}",
                    sim.tick);
            }
            if sim.blueprints.iter().all(|b| b.done) { break; }
        }
        assert!(sim.blueprints.iter().all(|b| b.done),
            "both blueprints should complete: {:?}", sim.blueprints);
    }

    #[test]
    fn research_bench_and_bed_are_exclusive() {
        let mut sim = Sim::new(3);
        sim.auto_l2 = false;
        sim.submit_intent(Intent { pawn_id: 0, action_id: "core:research".into(),
            params: serde_json::json!({}), source: "player".into() }).unwrap();
        // the single research bench is claimed: second researcher rejected
        let r = sim.submit_intent(Intent { pawn_id: 1, action_id: "core:research".into(),
            params: serde_json::json!({}), source: "player".into() });
        assert!(r.is_err(), "second pawn must not share the research bench");
        // beds: three pawns, three beds, all distinct targets
        for pid in 0..3 {
            sim.submit_intent(Intent { pawn_id: pid, action_id: "core:sleep".into(),
                params: serde_json::json!({}), source: "player".into() }).unwrap();
        }
        let mut targets: Vec<(i32, i32)> = sim.pawns.iter()
            .map(|p| { let j = p.job.as_ref().unwrap(); (j.tx, j.ty) }).collect();
        targets.sort(); targets.dedup();
        assert_eq!(targets.len(), 3, "each sleeper needs its own bed: {targets:?}");
    }


    #[test]
    fn blueprint_without_planks_auto_saws_and_builds() {
        // Regression (Hu): cabin + workbench blueprints placed with zero
        // planks and NO manual bill -> nobody sawed, nobody built, pawns
        // relaxed. Material demand must auto-order production and chop.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.load_characters(include_str!("../../mods/characters/characters.json")).unwrap();
        for i in 0..8 { sim.apply_l3_direction(i, &MockL3).unwrap(); }
        for y in 38..46 { for x in 38..48 {
            if sim.object_at(x, y) == Some(ObjKind::Tree) { sim.set_object(x, y, None); }
        }}
        sim.place_prefab("cabin2", 40, 40, 0).unwrap();
        sim.place_blueprint("workbench", 56, 52).unwrap();
        assert_eq!(sim.stock_of("plank"), 0);
        // missing-material alert is exposed for UI
        let alerts = sim.material_alerts();
        assert!(alerts.as_array().unwrap().iter()
            .any(|a| a["item"] == "plank" && a["missing"].as_i64().unwrap() > 0),
            "alerts: {alerts}");
        let start: Vec<(i32, i32)> = sim.pawns.iter().map(|p| (p.x, p.y)).collect();
        let mut moved = false; let mut saw_bill = false; let mut built = 0usize;
        for _ in 0..9000 {
            sim.step();
            if sim.pawns.iter().zip(&start).any(|(p, s)| (p.x, p.y) != *s) { moved = true; }
            if sim.bills.iter().any(|b| b.auto && b.recipe_id == "make_plank") { saw_bill = true; }
            built = sim.blueprints.iter().filter(|b| b.done).count();
            if built >= 10 { break; }
        }
        assert!(moved, "pawns never moved");
        assert!(saw_bill, "no auto saw bill created; bills={:?}", sim.bills);
        assert!(built >= 10, "only {built} blueprint cells built; stock={:?}", sim.stock_map());
        assert!(sim.stock_map().get("food").copied().unwrap_or(0) > 0
            || sim.has_event("item_hauled", Some(("item", "food"))));
    }

    #[test]
    fn cabin_prefab_builds_two_person_house() {
        // Prefab blueprint: one placement -> floor/walls/door/furniture
        // blueprints, delivered + built in parallel (1 pawn per cell).
        let mut sim = Sim::new(9);
        for y in 18..25 { for x in 18..27 {
            if sim.object_at(x, y) == Some(ObjKind::Tree) {
                sim.set_object(x, y, None);
            }
            sim.set_terrain(x, y, Terrain::Grass);
        }}
        // total cost is plank-based (production queue makes planks)
        let defs = prefab_defs();
        assert_eq!(defs[0]["total_needs"]["plank"], 77);
        assert!(defs[0]["total_needs"].get("parts").is_none(), "cabin must be buildable: parts have no source yet");
        sim.spawn_item("plank", 90, 50, 50);
        sim.spawn_item("parts", 4, 50, 50);
        sim.spawn_item("food", 60, 50, 50);
        let gid = sim.place_prefab("cabin2", 20, 20, 0).unwrap();
        let cells = sim.blueprints.iter()
            .filter(|b| b.group_id == Some(gid)).count();
        assert_eq!(cells, 45, "15 floor + 19 wall + door + 8 furniture + 2 zone");
        // overlapping placement is rejected atomically
        assert!(sim.place_prefab("cabin2", 21, 20, 0).is_err());
        for _ in 0..30000 {
            sim.step();
            if sim.blueprints.iter().all(|b| b.done) { break; }
        }
        assert!(sim.blueprints.iter().all(|b| b.done),
            "cabin not finished: {}/{} done",
            sim.blueprints.iter().filter(|b| b.done).count(), cells);
        // structure: perimeter walls, door south, floor inside
        assert_eq!(sim.object_at(20, 20), Some(ObjKind::Wall));
        assert_eq!(sim.object_at(26, 24), Some(ObjKind::Wall));
        assert_eq!(sim.object_at(23, 24), Some(ObjKind::Door));
        assert!(sim.walkable_at(23, 24), "door must be passable");
        assert_eq!(sim.terrain_at(23, 22), Terrain::Floor);
        // living furniture for two
        assert_eq!(sim.object_at(21, 21), Some(ObjKind::Bed));
        assert_eq!(sim.object_at(25, 21), Some(ObjKind::Bed));
        assert_eq!(sim.object_at(22, 22), Some(ObjKind::Table));
        assert_eq!(sim.object_at(21, 22), Some(ObjKind::Chair));
        assert_eq!(sim.object_at(24, 22), Some(ObjKind::Lamp));
        assert_eq!(sim.object_at(23, 21), Some(ObjKind::Heater));
        assert_eq!(sim.object_at(25, 22), Some(ObjKind::WaterTank));
        assert_eq!(sim.zone_at(21, 23), Some(ZoneKind::Stockpile));
        // room detection labels the enclosed cabin
        let rooms = sim.rooms();
        assert!(rooms.as_array().unwrap().iter()
            .any(|r| r["label_key"] == "room.cabin" && r["beds"] == 2),
            "rooms: {rooms}");
        // rotation: door moves to the west side at rot 1
        let mut sim2 = Sim::new(9);
        for y in 18..28 { for x in 18..28 {
            if sim2.object_at(x, y) == Some(ObjKind::Tree) {
                sim2.set_object(x, y, None);
            }
        }}
        sim2.place_prefab("cabin2", 20, 20, 1).unwrap();
        assert!(sim2.blueprints.iter().any(|b| b.structure == "door"
            && b.x == 20 && b.y == 23), "rotated door: {:?}",
            sim2.blueprints.iter().filter(|b| b.structure == "door")
                .map(|b| (b.x, b.y)).collect::<Vec<_>>());
    }


    #[test]
    fn buildable_singles_workbench_furniture_zones() {
        // Architect singles: workbench/bed (plank cost, delivered +
        // built), stockpile/growing zones (free). Catalogue is core data.
        let defs = blueprint_defs();
        let wb = defs.as_array().unwrap().iter()
            .find(|d| d["structure"] == "workbench").unwrap();
        assert_eq!(wb["needs"]["plank"], 6);
        let mut sim = Sim::new(9);
        sim.spawn_item("plank", 20, 50, 50);
        sim.spawn_item("food", 30, 50, 50);
        assert!(sim.place_blueprint("nope", 20, 20).is_err());
        sim.place_blueprint("workbench", 20, 20).unwrap();
        sim.place_blueprint("bed", 22, 20).unwrap();
        sim.place_blueprint("lamp", 24, 20).unwrap();
        sim.place_blueprint("stockpile", 26, 20).unwrap();
        sim.place_blueprint("growing", 28, 20).unwrap();
        for _ in 0..9000 {
            sim.step();
            if sim.blueprints.iter().all(|b| b.done) { break; }
        }
        assert!(sim.blueprints.iter().all(|b| b.done),
            "singles not built: {:?}", sim.blueprints);
        assert_eq!(sim.object_at(20, 20), Some(ObjKind::Workbench));
        assert_eq!(sim.object_at(22, 20), Some(ObjKind::Bed));
        assert_eq!(sim.object_at(24, 20), Some(ObjKind::Lamp));
        assert_eq!(sim.zone_at(26, 20), Some(ZoneKind::Stockpile));
        assert_eq!(sim.zone_at(28, 20), Some(ZoneKind::Growing));
    }

    #[test]
    fn move_object_reinstalls_with_durability() {
        // Relocation: pawn carries the furniture itself, no material
        // cost, durability preserved, one mover (reservation).
        let mut sim = Sim::new(9);
        sim.spawn_item("food", 20, 50, 50);
        assert_eq!(sim.object_at(48, 48), Some(ObjKind::Bed));
        sim.object_state.get_mut("48,48").unwrap().durability = 37;
        sim.set_object(44, 44, None);
        sim.set_object(40, 40, Some(ObjKind::Wall));
        assert!(sim.order_move_object(40, 40, 41, 40).is_err(),
            "walls cannot be moved");
        assert!(sim.order_move_object(48, 48, 48, 48).is_err());
        sim.order_move_object(48, 48, 44, 44).unwrap();
        assert!(sim.order_move_object(48, 48, 45, 44).is_err(),
            "duplicate move order must be rejected");
        for _ in 0..6000 {
            sim.step();
            let movers = sim.pawns.iter()
                .filter(|p| p.job.as_ref().map_or(false,
                    |j| j.action_id == "core:move_object")).count();
            assert!(movers <= 1, "move claimed by {movers} pawns");
            if sim.blueprints.iter().all(|b| b.done) { break; }
        }
        assert!(sim.blueprints.iter().all(|b| b.done), "move not finished");
        assert_eq!(sim.object_at(48, 48), None, "source cell vacated");
        assert_eq!(sim.object_at(44, 44), Some(ObjKind::Bed));
        assert_eq!(sim.object_state_at(44, 44).unwrap().durability, 37,
            "durability travels with the furniture");
        assert!(sim.has_event("object_moved", Some(("structure", "bed"))));
        // terminal relocation keeps LAN bookkeeping in sync
        sim.set_object(54, 50, Some(ObjKind::Terminal));
        sim.terminals.push((54, 50)); sim.has_terminal = true;
        sim.set_object(56, 50, None);
        sim.order_move_object(54, 50, 56, 50).unwrap();
        for _ in 0..6000 {
            sim.step();
            if sim.object_at(56, 50) == Some(ObjKind::Terminal) { break; }
        }
        assert_eq!(sim.object_at(56, 50), Some(ObjKind::Terminal));
        assert!(sim.terminals.contains(&(56, 50))
            && !sim.terminals.contains(&(54, 50)) && sim.has_terminal);
    }

    #[test]
    fn targeted_demolish_and_goto_orders() {
        // Right-click paths: targeted intent pins the exact cell;
        // demolish works on furniture with a partial plank refund;
        // goto ends ON the ordered cell.
        let mut sim = Sim::new(9);
        sim.spawn_item("food", 20, 50, 50);
        sim.set_object(46, 50, Some(ObjKind::Table));
        sim.submit_intent(Intent { pawn_id: 0,
            action_id: "core:demolish".into(),
            params: serde_json::json!({"x": 46, "y": 50}),
            source: "player".into() }).unwrap();
        assert_eq!(sim.pawns[0].job.as_ref().unwrap().tx, 46);
        sim.order_goto(1, 45, 52).unwrap();
        assert!(sim.order_goto(1, 52, 50).is_err(),
            "goto into a workbench cell must be rejected");
        let mut reached = false;
        for _ in 0..3000 {
            sim.step();
            // L2 reassigns the pawn after arrival, so record the
            // exact-cell arrival when it happens
            if (sim.pawns[1].x, sim.pawns[1].y) == (45, 52) { reached = true; }
            if sim.object_at(46, 50).is_none() && reached { break; }
        }
        assert_eq!(sim.object_at(46, 50), None, "table demolished");
        assert!(sim.stock_of("plank") >= 1,
            "demolish refunds planks: {:?}", sim.stock_map());
        assert!(reached, "goto ends on the exact cell");
    }

    #[test]
    fn production_bill_makes_planks_with_tool() {
        // Bill queue: order 2x make_plank (wood + saw -> 3 planks each),
        // output is hauled into the stockpile; queue then empties.
        let mut sim = Sim::new(9);
        assert_eq!(sim.stock_of("saw"), 1, "starting tool kit");
        sim.spawn_item("wood", 10, 50, 50);
        sim.spawn_item("food", 20, 50, 50);
        let bid = sim.add_bill("make_plank", "count", 2).unwrap();
        for _ in 0..6000 {
            sim.step();
            if sim.bills.is_empty() && sim.stock_of("plank") >= 6 { break; }
        }
        assert!(sim.bills.is_empty(), "count bill must finish and leave queue");
        assert!(sim.stock_of("plank") >= 6,
            "planks must be produced into stock: {:?}", sim.stock_map());
        assert_eq!(sim.stock_of("saw"), 1, "tool is equipment, not consumed");
        assert!(sim.has_event("bill_completed", Some(("recipe", "make_plank"))));
        let _ = bid;
        // missing tool blocks the bill (no production, reason reported)
        sim.deduct("saw", 1);
        let bid2 = sim.add_bill("make_plank", "count", 1).unwrap();
        let bill = sim.bills.iter().find(|b| b.id == bid2).unwrap().clone();
        assert_eq!(sim.bill_blocked(&bill).as_deref(), Some("missing_tool:saw"));
        let plank_before = sim.stock_of("plank");
        sim.run(600);
        assert_eq!(sim.stock_of("plank"), plank_before,
            "no saw = no planks");
        // queue controls: suspend / reorder / delete / until-stock
        let b3 = sim.add_bill("preserve_food", "until", 3).unwrap();
        sim.set_bill_suspended(b3, true).unwrap();
        assert_eq!(sim.bills[1].suspended, true);
        sim.move_bill(b3, -1).unwrap();
        assert_eq!(sim.bills[0].id, b3, "reorder moves bill up");
        sim.delete_bill(b3).unwrap();
        assert!(sim.bills.iter().all(|b| b.id != b3));
        assert!(sim.add_bill("nope", "count", 1).is_err());
    }

    #[test]
    fn save_v2_layers_and_v1_migration() {
        let mut sim = Sim::new(11);
        sim.run(100);
        let saved = sim.save_json();
        let v: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(v["save_version"], 3);
        assert_eq!(v["terrain"].as_array().unwrap().len(), 10000);
        assert!(v["zones"].as_array().unwrap().iter()
            .any(|z| z["x"] == 50 && z["y"] == 50 && z["kind"] == 5));
        let mut sim2 = Sim::new(999);
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.state_hash(), sim.state_hash());
        assert_eq!(sim2.terrain_at(48, 48), Terrain::Floor);
        assert_eq!(sim2.object_at(48, 48), Some(ObjKind::Bed));
        assert_eq!(sim2.zone_at(50, 50), Some(ZoneKind::Stockpile));
        // v1 save (single tiles array) migrates into layers
        let mut v1 = v.clone();
        v1["save_version"] = serde_json::json!(1);
        v1["tiles"] = sim.snapshot()["tiles"].clone();
        v1.as_object_mut().unwrap().remove("terrain");
        v1.as_object_mut().unwrap().remove("objects");
        v1.as_object_mut().unwrap().remove("zones");
        let mut sim3 = Sim::new(999);
        sim3.load_json(&v1.to_string()).unwrap();
        assert_eq!(sim3.zone_at(50, 50), Some(ZoneKind::Stockpile));
        assert_eq!(sim3.object_at(48, 48), Some(ObjKind::Bed));
        assert_eq!(sim3.object_at(52, 50), Some(ObjKind::CraftingBench));
        // documented v1 loss: ground under objects was never stored
        assert_eq!(sim3.terrain_at(48, 48), Terrain::Grass);
        assert!(sim3.object_state_at(50, 50).is_none(),
            "stockpile is a zone now, not an object with durability");
    }


    #[test]
    fn stations_split_research_stove_crafting() {
        // Starting camp: dedicated stations, no generic workbench.
        let mut sim = Sim::new(3);
        sim.auto_l2 = false;
        assert_eq!(sim.object_at(52, 48), Some(ObjKind::ResearchBench));
        assert_eq!(sim.object_at(51, 50), Some(ObjKind::Stove));
        assert_eq!(sim.object_at(52, 50), Some(ObjKind::CraftingBench));
        // research targets the research bench, not a workbench
        sim.submit_intent(Intent { pawn_id: 0, action_id: "core:research".into(),
            params: serde_json::json!({}), source: "player".into() }).unwrap();
        let j = sim.pawns[0].job.as_ref().unwrap();
        assert_eq!((j.tx, j.ty), (52, 48), "research only at research bench");
        sim.pawns[0].job = None;
        // no research bench -> research has no station (workbench is
        // NOT a research fallback)
        sim.set_object(52, 48, None);
        sim.set_object(52, 48, Some(ObjKind::Workbench));
        assert!(sim.submit_intent(Intent { pawn_id: 0,
            action_id: "core:research".into(),
            params: serde_json::json!({}), source: "player".into() }).is_err(),
            "generic workbench must not do research");
        // bills go to their home station: planks -> crafting bench,
        // purify -> stove, in parallel (different stations)
        let mut sim = Sim::new(3);
        sim.auto_l2 = false;
        sim.spawn_item("wood", 4, 50, 50);
        sim.spawn_item("raw_water", 4, 50, 50);
        sim.add_bill("make_plank", "count", 1).unwrap();
        sim.add_bill("purify_water", "count", 1).unwrap();
        sim.step();
        let targets: Vec<(i32, i32)> = sim.pawns.iter()
            .filter_map(|p| p.job.as_ref())
            .filter(|j| j.action_id == "core:bill")
            .map(|j| (j.tx, j.ty)).collect();
        assert!(targets.contains(&(52, 50)), "planks at crafting bench: {targets:?}");
        assert!(targets.contains(&(51, 50)), "purify at stove: {targets:?}");
        // old save compat: only a generic workbench -> production
        // still runs there (fallback), blocked reason names the station
        let mut sim = Sim::new(3);
        sim.auto_l2 = false;
        sim.set_object(51, 50, None);
        sim.set_object(52, 50, None);
        sim.spawn_item("wood", 2, 50, 50);
        let bid = sim.add_bill("make_plank", "count", 1).unwrap();
        let bill = sim.bills.iter().find(|b| b.id == bid).unwrap().clone();
        assert_eq!(sim.bill_blocked(&bill).as_deref(),
            Some("no_crafting_bench"));
        sim.set_object(52, 50, Some(ObjKind::Workbench));
        assert!(sim.bill_blocked(&bill).is_none(),
            "workbench fallback unblocks old saves");
        sim.step();
        assert!(sim.pawns.iter().any(|p| p.job.as_ref().map_or(false,
            |j| j.action_id == "core:bill" && (j.tx, j.ty) == (52, 50))),
            "bill runs at generic workbench fallback");
        // new stations are buildable blueprints
        for st in ["research_bench", "stove", "crafting_bench"] {
            assert!(BUILDABLE.contains(&st), "{st} buildable");
            assert!(structure_kind(st).is_some());
        }
        assert_eq!(ObjKind::from_code(4), Some(ObjKind::Workbench),
            "old save code 4 still loads as workbench");
    }

    #[test]
    fn walls_block_pawns_doors_pass() {
        // Enclosed 3x3 room, pawn inside, goto outside: no door ->
        // pawn stays inside; with a door -> pawn walks out through it.
        let build_room = |door: bool| {
            let mut sim = Sim::new(5);
            sim.auto_l2 = false;
            for y in 20..=24 { for x in 20..=24 {
                sim.set_object(x, y, None);
            }}
            for x in 20..=24 {
                sim.set_object(x, 20, Some(ObjKind::Wall));
                sim.set_object(x, 24, Some(ObjKind::Wall));
            }
            for y in 21..=23 {
                sim.set_object(20, y, Some(ObjKind::Wall));
                sim.set_object(24, y, Some(ObjKind::Wall));
            }
            if door { sim.set_object(22, 24, Some(ObjKind::Door)); }
            sim.pawns[0].x = 22; sim.pawns[0].y = 22;
            sim.pawns[0].hunger = 100.0; sim.pawns[0].sleep = 100.0;
            sim
        };
        let mut sim = build_room(false);
        assert!(!sim.walkable_at(22, 24), "wall impassable");
        sim.order_goto(0, 22, 28).unwrap();
        for _ in 0..60 {
            sim.step();
            let p = &sim.pawns[0];
            assert!((21..=23).contains(&p.x) && (21..=23).contains(&p.y),
                "pawn escaped walled room to {},{}", p.x, p.y);
            assert!(sim.walkable_at(p.x, p.y),
                "pawn inside blocking object at {},{}", p.x, p.y);
        }
        let mut sim = build_room(true);
        assert!(sim.walkable_at(22, 24), "door passable");
        sim.order_goto(0, 22, 28).unwrap();
        let mut through_door = false;
        for _ in 0..60 {
            sim.step();
            let p = &sim.pawns[0];
            if (p.x, p.y) == (22, 24) { through_door = true; }
            assert!(sim.walkable_at(p.x, p.y));
            if (p.x, p.y) == (22, 28) { break; }
        }
        assert_eq!((sim.pawns[0].x, sim.pawns[0].y), (22, 28),
            "pawn exits through the door");
        assert!(through_door, "path went through door cell");
        // furniture blocks too: goto into a crafting bench rejected,
        // and a wall built on a pawn pushes the pawn out (no trapping,
        // no walking out through the wall afterwards)
        let mut sim = Sim::new(5);
        sim.auto_l2 = false;
        assert!(sim.order_goto(0, 52, 50).is_err(),
            "goto into crafting bench rejected");
        sim.pawns[0].x = 30; sim.pawns[0].y = 30;
        sim.set_object(30, 30, Some(ObjKind::Wall));
        let p = &sim.pawns[0];
        assert_ne!((p.x, p.y), (30, 30), "pawn pushed out of new wall");
        assert!(sim.walkable_at(p.x, p.y));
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
    fn work_priorities_gate_and_order_construction() {
        // Disabled construction: nobody autonomously builds; the
        // blueprint waits. Re-enable one pawn at priority 1 and that
        // pawn (not a priority-4 pawn) gets the construction job.
        let mut sim = Sim::new(9);
        sim.spawn_item("wood", 10, 50, 50);
        sim.spawn_item("food", 20, 50, 50);
        for pid in 0..3 {
            sim.set_work_priority(pid, "construction", 0).unwrap();
        }
        assert!(sim.set_work_priority(0, "nope", 1).is_err());
        assert!(sim.set_work_priority(0, "construction", 5).is_err());
        let bid = sim.place_blueprint("wall", 46, 50).unwrap();
        sim.run(300);
        assert!(!sim.blueprints[bid as usize].done,
            "construction disabled for all: blueprint must wait");
        assert_eq!(sim.object_at(46, 50), None);
        // L2 intent for a disabled group is rejected, player order is not
        assert!(sim.submit_intent(Intent { pawn_id: 0,
            action_id: "core:build_wall".into(),
            params: serde_json::json!({}), source: "l2".into() }).is_err());
        // pawn 2 = priority 1, pawn 1 = priority 4, pawn 0 stays disabled
        sim.set_work_priority(2, "construction", 1).unwrap();
        sim.set_work_priority(1, "construction", 4).unwrap();
        for p in &mut sim.pawns { p.job = None; p.hunger = 90.0; p.sleep = 90.0; }
        sim.assign_logistics();
        let builder = sim.pawns.iter()
            .find(|p| p.job.as_ref()
                .map_or(false, |j| j.blueprint_id == Some(bid)))
            .map(|p| p.id);
        assert_eq!(builder, Some(2),
            "priority-1 pawn gets construction before priority-4");
        sim.run(2000);
        assert!(sim.blueprints[bid as usize].done);
        assert_eq!(sim.object_at(46, 50), Some(ObjKind::Wall));
        // priorities survive save/load and appear in the snapshot
        let snap = sim.snapshot();
        assert_eq!(snap["pawns"][2]["work_priorities"]["construction"], 1);
        assert!(snap["work_groups"].as_array().unwrap()
            .iter().any(|g| g == "construction"));
        let saved = sim.save_json();
        let mut sim2 = Sim::new(999);
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.pawns[2].work_priority("construction"), 1);
        assert_eq!(sim2.pawns[0].work_priority("construction"), 0);
    }

    #[test]
    fn construction_skill_speeds_building() {
        // Same blueprint, same spot: level-20 builder finishes the
        // work phase much sooner than level-0 (0.5 vs 2.0 work/tick).
        let build_ticks = |level: u8| -> u64 {
            let mut sim = Sim::new(9);
            sim.auto_l2 = false;
            sim.spawn_item("wood", 10, 50, 50);
            sim.pawns[0].attr.as_mut().unwrap()
                .skills.get_mut("construction").unwrap().level = level;
            sim.pawns[0].x = 45; sim.pawns[0].y = 50;
            let bid = sim.place_blueprint("wall", 46, 50).unwrap();
            // materials pre-delivered: pure construction work phase
            sim.blueprints[bid as usize].delivered
                .insert("wood".into(), 2);
            sim.order_build(0, 46, 50).unwrap();
            assert_eq!(sim.pawns[0].job.as_ref().unwrap().action_id,
                       "core:build_blueprint");
            let total = sim.blueprints[bid as usize].work_total;
            assert!(total > 0);
            for t in 0..2000 {
                sim.step();
                if sim.blueprints[bid as usize].done { return t; }
                // progress syncs to the blueprint for the progress bar
                assert!(sim.blueprints[bid as usize].work_left <= total);
            }
            u64::MAX
        };
        let slow = build_ticks(0);
        let fast = build_ticks(20);
        assert!(fast < slow, "level20 {fast} must beat level0 {slow}");
        assert!(fast * 2 < slow,
            "level20 should be >2x faster: fast={fast} slow={slow}");
    }

    #[test]
    fn right_click_build_order_and_cancel_refund() {
        // order_build: chosen pawn delivers then builds, even with
        // construction disabled in the Work panel (direct order).
        let mut sim = Sim::new(9);
        sim.auto_l2 = false;
        sim.spawn_item("plank", 10, 50, 50);
        sim.spawn_item("food", 20, 50, 50);
        sim.set_work_priority(1, "construction", 0).unwrap();
        let bid = sim.place_blueprint("bed", 46, 50).unwrap();
        sim.order_build(1, 46, 50).unwrap();
        assert_eq!(sim.pawns[1].job.as_ref().unwrap().action_id,
                   "core:deliver", "missing material: deliver first");
        // exclusive: a second pawn cannot take the same blueprint
        assert!(sim.order_build(0, 46, 50).is_err());
        for _ in 0..3000 {
            sim.step();
            if sim.blueprints[bid as usize].done { break; }
            // after delivery the same pawn must be re-orderable to build
            if sim.pawns[1].job.is_none()
                && !sim.blueprints[bid as usize].done {
                sim.order_build(1, 46, 50).unwrap();
            }
        }
        assert!(sim.blueprints[bid as usize].done);
        assert_eq!(sim.object_at(46, 50), Some(ObjKind::Bed));
        assert!(sim.decisions_for(1).iter()
            .any(|d| d.action_id == "core:build_blueprint"
                && d.decided_by == "player"));
        // cancel: delivered materials refunded in full, worker stops
        let mut sim = Sim::new(9);
        sim.auto_l2 = false;
        sim.spawn_item("plank", 10, 50, 50);
        let bid = sim.place_blueprint("bed", 46, 50).unwrap();
        sim.blueprints[bid as usize].delivered.insert("plank".into(), 3);
        sim.order_build(0, 46, 50).unwrap(); // deliver the last plank
        sim.cancel_blueprint(bid).unwrap();
        assert!(sim.blueprints[bid as usize].cancelled);
        assert!(sim.pawns[0].job.is_none(), "worker stops on cancel");
        assert_eq!(sim.stock_of("plank"), 13,
            "3 delivered planks refunded on top of the 10 in stock");
        assert!(sim.cancel_blueprint(bid).is_err(), "double cancel rejected");
        assert!(sim.has_event("blueprint_cancelled",
            Some(("structure", "bed"))));
        // group cancel refunds every pending cell of a prefab
        let mut sim = Sim::new(9);
        sim.auto_l2 = false;
        let g = sim.place_prefab("cabin2", 56, 30, 0).unwrap();
        sim.blueprints[0].delivered.insert("plank".into(), 1);
        let n = sim.cancel_blueprint_group(g).unwrap();
        assert!(n > 10, "cabin cells cancelled: {n}");
        assert!(sim.blueprints.iter().all(|b| b.done && b.cancelled));
        assert_eq!(sim.stock_of("plank"), 1);
        assert_eq!(sim.blueprint_demand("plank"), 0);
    }

    #[test]
    fn delete_zone_keeps_items_and_reroutes_or_pauses_hauling() {
        let mut sim = Sim::new(9);
        sim.auto_l2 = false;
        // connected stockpile (50,50)+(51,50), separate one at (60,50)
        sim.set_zone(51, 50, Some(ZoneKind::Stockpile));
        sim.set_zone(60, 50, Some(ZoneKind::Stockpile));
        sim.spawn_item("wood", 7, 50, 50);
        sim.spawn_item("food", 4, 51, 50);
        // pawn mid-haul toward the connected stockpile
        sim.pawns[0].job = Some(Job { action_id: "core:haul".into(),
            tx: 50, ty: 50, work_left: 0, stack_id: None,
            blueprint_id: None, bill_id: None,
            carrying: Some(("wood".into(), 2)), carrying_object: None,
            carrying_state: None, phase: 1, work_acc: 0.0 });
        let n = sim.delete_zone(50, 50).unwrap();
        assert_eq!(n, 2, "connected zone deleted as one area");
        assert_eq!(sim.zone_at(50, 50), None);
        assert_eq!(sim.zone_at(51, 50), None);
        assert_eq!(sim.zone_at(60, 50), Some(ZoneKind::Stockpile),
            "separate stockpile untouched");
        // items stay on the ground, counts intact
        assert_eq!(sim.items.iter()
            .filter(|i| i.item == "wood" && (i.x, i.y) == (50, 50))
            .map(|i| i.count).sum::<i64>(), 7);
        assert_eq!(sim.items.iter()
            .filter(|i| i.item == "food" && (i.x, i.y) == (51, 50))
            .map(|i| i.count).sum::<i64>(), 4);
        // haul retargeted to the remaining stockpile
        let j = sim.pawns[0].job.as_ref().unwrap();
        assert_eq!((j.tx, j.ty), (60, 50), "haul rerouted");
        assert!(sim.has_event("zone_deleted",
            Some(("structure", "stockpile"))));
        // deleting the last stockpile pauses hauling + warns
        sim.delete_zone(60, 50).unwrap();
        assert!(!sim.has_stockpile());
        assert!(sim.pawns[0].job.is_none(), "haul paused, job released");
        let (px, py) = (sim.pawns[0].x, sim.pawns[0].y);
        assert!(sim.items.iter().any(|i| i.item == "wood"
            && i.count >= 2 && (i.x, i.y) == (px, py)),
            "carried wood dropped at pawn, not destroyed");
        assert_eq!(sim.zone_alerts()[0]["kind"], "no_stockpile");
        assert_eq!(sim.snapshot()["zone_alerts"][0]["kind"], "no_stockpile");
        // no new haul jobs are dispatched without a stockpile
        sim.spawn_item("parts", 3, 45, 50);
        sim.run(20);
        assert!(sim.pawns.iter().all(|p| p.job.as_ref()
            .map_or(true, |j| j.action_id != "core:haul")),
            "hauling stays paused");
        assert_eq!(sim.items.iter()
            .filter(|i| i.item == "parts" && (i.x, i.y) == (45, 50))
            .map(|i| i.count).sum::<i64>(), 3, "loose items preserved");
        // growing zone + rect erase (partial allowed)
        sim.set_zone(20, 20, Some(ZoneKind::Growing));
        sim.set_zone(21, 20, Some(ZoneKind::Growing));
        sim.set_zone(22, 20, Some(ZoneKind::Growing));
        assert_eq!(sim.delete_zone_rect(20, 20, 21, 20), 2);
        assert_eq!(sim.zone_at(22, 20), Some(ZoneKind::Growing));
        assert!(sim.delete_zone(20, 20).is_err(), "no zone = error");
    }


    #[test]
    fn designation_dispatch_follows_work_priority() {
        // RW Orders: publish chop to everyone; the pawn with the best
        // gathering priority picks it up, not a player-chosen pawn.
        let mut sim = Sim::new(11);
        sim.auto_l2 = false;
        // tree near camp
        sim.set_object(55, 50, Some(ObjKind::Tree));
        for p in &mut sim.pawns {
            p.work_priorities.insert("gathering".into(), 4);
        }
        sim.pawns[2].work_priorities.insert("gathering".into(), 1);
        sim.designate("chop", 55, 50).unwrap();
        sim.step();
        let worker = sim.pawns.iter().find(|p| p.job.as_ref()
            .map_or(false, |j| j.action_id == "core:chop"
                && (j.tx, j.ty) == (55, 50))).map(|p| p.id);
        assert_eq!(worker, Some(2), "priority-1 gatherer takes the order");
        // disabled group: nobody takes a new designation
        let mut sim2 = Sim::new(11);
        sim2.auto_l2 = false;
        sim2.set_object(55, 50, Some(ObjKind::Tree));
        for p in &mut sim2.pawns {
            p.work_priorities.insert("gathering".into(), 0);
        }
        sim2.designate("chop", 55, 50).unwrap();
        sim2.step();
        assert!(sim2.pawns.iter().all(|p| p.job.is_none()),
            "gathering disabled for all = designation waits");
        assert_eq!(sim2.designations.len(), 1, "order stays published");
        // cancel designation (single + rect box)
        assert_eq!(sim2.cancel_designation(Some("chop"), 55, 50), 1);
        assert!(sim2.designations.is_empty());
        sim2.set_object(56, 50, Some(ObjKind::Tree));
        sim2.set_object(57, 50, Some(ObjKind::Tree));
        assert_eq!(sim2.designate_rect("chop", 55, 50, 57, 50), 3);
        assert_eq!(sim2.cancel_designations_rect(55, 50, 57, 50), 3);
    }

    #[test]
    fn prioritize_assigns_selected_pawn_over_priority_table() {
        // RW: select pawn, right-click target = that pawn does it now,
        // even with gathering disabled in the Work table.
        let mut sim = Sim::new(12);
        sim.auto_l2 = false;
        sim.set_object(55, 50, Some(ObjKind::Tree));
        sim.pawns[1].work_priorities.insert("gathering".into(), 0);
        sim.prioritize(1, "chop", 55, 50).unwrap();
        let j = sim.pawns[1].job.as_ref().unwrap();
        assert_eq!(j.action_id, "core:chop");
        assert_eq!((j.tx, j.ty), (55, 50));
        assert_eq!(sim.designations.len(), 1,
            "prioritize also publishes the designation");
        // reservation: another pawn cannot take the same target
        assert!(sim.prioritize(2, "chop", 55, 50).is_err());
        // decision audit records the player as decider
        assert!(sim.decisions.iter().any(|d| d.pawn_id == 1
            && d.decided_by == "player"));
    }

    #[test]
    fn wall_materials_cost_durability_and_refund() {
        let mut sim = Sim::new(13);
        sim.auto_l2 = false;
        // costs differ per material
        assert_eq!(blueprint_cost("wall_wood", false)["wood"], 2);
        assert_eq!(blueprint_cost("wall_stone", false)["stone_block"], 2);
        assert_eq!(blueprint_cost("wall_metal", false)["steel"], 2);
        assert_eq!(blueprint_category("wall_stone"), "structure");
        assert_eq!(blueprint_category("lamp"), "power");
        // build a stone wall: material + durability recorded
        sim.spawn_item("stone_block", 4, 50, 50);
        sim.place_blueprint("wall_stone", 60, 60).unwrap();
        sim.run(600);
        assert_eq!(sim.object_at(60, 60), Some(ObjKind::Wall));
        let st = sim.object_state_at(60, 60).unwrap();
        assert_eq!(st.material.as_deref(), Some("stone"));
        assert_eq!(st.max_durability, 300);
        let snap = sim.snapshot();
        let obj = snap["objects"].as_array().unwrap().iter()
            .find(|o| o["x"] == 60 && o["y"] == 60).unwrap();
        assert_eq!(obj["material"], "stone", "snapshot carries material");
        // demolish refunds the wall's own material
        sim.designate("demolish", 60, 60).unwrap();
        sim.run(600);
        assert_eq!(sim.object_at(60, 60), None);
        assert!(sim.stock_map().get("stone_block").copied().unwrap_or(0)
            + sim.items.iter().filter(|i| i.item == "stone_block")
                .map(|i| i.count).sum::<i64>() >= 3,
            "stone_block refunded (4 - 2 built + 1 refund)");
        // metal wall durability, legacy wall = wood
        sim.set_wall(61, 60, "metal");
        assert_eq!(sim.object_state_at(61, 60).unwrap().max_durability, 250);
        sim.set_object(62, 60, Some(ObjKind::Wall));
        assert_eq!(sim.object_state_at(62, 60).unwrap()
            .material.as_deref(), Some("wood"));
        // save/load keeps material + designations
        sim.set_object(55, 50, Some(ObjKind::Tree));
        sim.designate("chop", 55, 50).unwrap();
        let saved = sim.save_json();
        let mut sim2 = Sim::new(13);
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.object_state_at(61, 60).unwrap()
            .material.as_deref(), Some("metal"));
        assert_eq!(sim2.designations.len(), 1);
        assert_eq!(sim2.designations[0].kind, "chop");
    }

    #[test]
    fn shift_queue_orders_run_in_sequence() {
        let mut sim = Sim::new(14);
        sim.auto_l2 = false;
        sim.prioritize(0, "goto", 52, 52).unwrap();
        let n = sim.queue_order(0, QueuedOrder {
            kind: "goto".into(), action_id: String::new(),
            x: 48, y: 48 }).unwrap();
        assert_eq!(n, 1, "second order queued behind the first");
        // run until both moves finish
        for _ in 0..400 {
            sim.step();
            if sim.pawns[0].job.is_none()
                && sim.pawns[0].job_queue.is_empty() { break; }
        }
        assert_eq!((sim.pawns[0].x, sim.pawns[0].y), (48, 48),
            "queued goto executed after the first");
        // cancel clears the queue too
        sim.prioritize(0, "goto", 52, 52).unwrap();
        sim.queue_order(0, QueuedOrder { kind: "goto".into(),
            action_id: String::new(), x: 48, y: 48 }).unwrap();
        sim.cancel_pawn_job(0).unwrap();
        assert!(sim.pawns[0].job_queue.is_empty());
    }

    #[test]
    fn mine_designation_yields_resource() {
        let mut sim = Sim::new(15);
        sim.auto_l2 = false;
        let node = sim.resources.iter()
            .find(|r| r.kind == "stone").cloned()
            .expect("stone nodes exist for stone walls");
        let (nx, ny) = (node.x.floor() as i32, node.y.floor() as i32);
        sim.designate("mine", nx, ny).unwrap();
        sim.run(800);
        let total_stone = sim.stock_map().get("stone").copied().unwrap_or(0)
            + sim.items.iter().filter(|i| i.item == "stone")
                .map(|i| i.count).sum::<i64>();
        assert!(total_stone > 0, "mined stone exists: {total_stone}");
    }

    #[test]
    fn door_is_the_only_way_through_a_wall() {
        // Hu door bug: pawn must enter via the door cell, never the
        // wall cells beside it (core path is 4-dir; client follows
        // BFS waypoints -- see web pawnPath).
        let mut sim = Sim::new(16);
        sim.auto_l2 = false;
        // horizontal wall row y=40, x=44..56, door at x=50
        for x in 44..=56 {
            sim.set_object(x, 40, Some(if x == 50 {
                ObjKind::Door } else { ObjKind::Wall }));
        }
        sim.pawns[0].x = 53; sim.pawns[0].y = 42; // right of the door
        sim.prioritize(0, "goto", 47, 38).unwrap(); // inside, left side
        let mut visited_door = false;
        for _ in 0..200 {
            sim.step();
            let (x, y) = (sim.pawns[0].x, sim.pawns[0].y);
            assert!(sim.object_at(x, y) != Some(ObjKind::Wall),
                "pawn inside wall at {x},{y}");
            if (x, y) == (50, 40) { visited_door = true; }
            if sim.pawns[0].job.is_none() { break; }
        }
        assert!(visited_door, "path went through the door cell");
        assert_eq!((sim.pawns[0].x, sim.pawns[0].y), (47, 38));
    }

    #[test]
    fn cancel_order_direction_move_and_bills() {
        let mut sim = Sim::new(9);
        sim.auto_l2 = false;
        sim.spawn_item("food", 5, 50, 50);
        sim.spawn_item("clean_water", 12, 50, 50);
        sim.spawn_item("wood", 5, 50, 50);
        // cancel current command: consumed food refunded
        sim.set_direction(0, "direction.chop",
            Some("core:chop".into()), "player").unwrap();
        sim.submit_intent(Intent { pawn_id: 0,
            action_id: "core:eat".into(), params: serde_json::json!({}),
            source: "player".into() }).unwrap();
        assert_eq!(sim.stock_of("food"), 4, "eat consumed 1 upfront");
        assert_eq!(sim.cancel_pawn_job(0).unwrap(), "core:eat");
        assert!(sim.pawns[0].job.is_none());
        assert_eq!(sim.stock_of("food"), 5, "cancel refunds the food");
        assert!(sim.cancel_pawn_job(0).is_err(), "nothing to cancel");
        // clear direction
        sim.clear_direction(0).unwrap();
        assert!(sim.pawns[0].direction.is_none());
        assert!(sim.clear_direction(0).is_err());
        // cancel pending move by source cell; furniture stays put
        sim.set_object(44, 44, None);
        sim.order_move_object(48, 48, 44, 44).unwrap();
        sim.cancel_move_object(48, 48).unwrap();
        assert!(sim.blueprints.iter().all(|b| b.done && b.cancelled));
        assert_eq!(sim.object_at(48, 48), Some(ObjKind::Bed));
        assert!(sim.cancel_move_object(48, 48).is_err());
        // production orders: delete active bill stops worker + refunds,
        // clear removes the rest
        let b1 = sim.add_bill("make_plank", "count", 2).unwrap();
        let b2 = sim.add_bill("make_plank", "count", 1).unwrap();
        sim.step(); // assigns a worker, deducts 1 wood
        let worker = sim.pawns.iter()
            .find(|p| p.job.as_ref().map_or(false,
                |j| j.bill_id == Some(b1))).map(|p| p.id);
        assert!(worker.is_some(), "bill worker assigned");
        assert_eq!(sim.stock_of("wood"), 4);
        sim.delete_bill(b1).unwrap();
        assert_eq!(sim.stock_of("wood"), 5, "ingredients refunded");
        assert!(sim.pawns.iter().all(|p| p.job.as_ref()
            .map_or(true, |j| j.bill_id != Some(b1))));
        assert_eq!(sim.clear_bills(), 1);
        assert!(sim.bills.is_empty());
        let _ = b2;
    }

    #[test]
    fn erase_rect_cancels_blueprints_and_orders_demolish() {
        let mut sim = Sim::new(9);
        sim.auto_l2 = false;
        sim.spawn_item("plank", 10, 50, 50);
        sim.spawn_item("food", 20, 50, 50);
        // blueprint + zone + furniture inside one box
        let bid = sim.place_blueprint("bed", 40, 40).unwrap();
        sim.blueprints[bid as usize].delivered.insert("plank".into(), 2);
        sim.set_zone(41, 40, Some(ZoneKind::Growing));
        sim.set_object(42, 40, Some(ObjKind::Table));
        let r = sim.erase_rect(39, 39, 43, 41);
        assert_eq!(r["zones_deleted"], 1);
        assert_eq!(r["blueprints_cancelled"], 1);
        assert_eq!(r["demolish_ordered"], 1);
        assert_eq!(sim.zone_at(41, 40), None);
        assert!(sim.blueprints[bid as usize].cancelled);
        assert_eq!(sim.stock_of("plank"), 12, "delivered planks refunded");
        assert_eq!(sim.demolish_orders, vec![(42, 40)]);
        // cancel the demolish designation before anyone starts
        sim.cancel_demolish(42, 40).unwrap();
        assert!(sim.demolish_orders.is_empty());
        assert_eq!(sim.object_at(42, 40), Some(ObjKind::Table));
        assert!(sim.cancel_demolish(42, 40).is_err());
        // re-order and let a worker actually demolish it
        assert_eq!(sim.order_demolish_rect(42, 40, 42, 40), 1);
        for _ in 0..3000 {
            sim.step();
            if sim.object_at(42, 40).is_none() { break; }
        }
        assert_eq!(sim.object_at(42, 40), None, "table demolished");
        assert!(sim.demolish_orders.is_empty());
    }

    #[test]
    fn agriculture_sow_grow_harvest_haul() {
        let mut sim = Sim::new(21);
        // spring, dirt (fertility 1.0) growing cells near camp
        for x in 44..47 {
            sim.set_terrain(x, 44, Terrain::Dirt);
            sim.set_object(x, 44, None);
            sim.set_zone(x, 44, Some(ZoneKind::Growing));
        }
        assert_eq!(sim.season(), "spring");
        assert_eq!(sim.fertility_at(44, 44), 1.0);
        sim.set_growing_crop("potato", 44, 44, 46, 44).unwrap();
        // sow happens autonomously; then fast-forward growth by
        // setting plants near maturity (4 grow-days is 14400 ticks)
        sim.run(600);
        assert_eq!(sim.crops.len(), 3, "all cells sown: {:?}", sim.crops);
        assert!(sim.has_event("crop_sown", Some(("crop", "potato"))));
        for c in &mut sim.crops { c.growth = 0.999; }
        sim.run(2000);
        assert!(sim.has_event("crop_harvested", Some(("crop", "potato"))),
            "harvest event; events: {:?}", &sim.events[..20.min(sim.events.len())]);
        let potatoes = sim.stock_map().get("potato").copied().unwrap_or(0);
        assert!(potatoes > 0, "harvest hauled to stockpile: {potatoes}");
        // out-of-season crop is not sown (rice: spring/summer only,
        // jump to winter) and low-fertility soil rejects rice
        let mut sim2 = Sim::new(21);
        sim2.tick = 3600 * 45; // day 46 -> winter (15d/season)
        assert_eq!(sim2.season(), "winter");
        sim2.set_terrain(44, 44, Terrain::Dirt);
        sim2.set_object(44, 44, None);
        sim2.set_zone(44, 44, Some(ZoneKind::Growing));
        sim2.set_growing_crop("rice", 44, 44, 44, 44).unwrap();
        sim2.run(400);
        assert!(sim2.crops.is_empty(), "no sowing out of season");
        // snapshot + save/load carry crops and zone crop choice
        let snap = sim.snapshot();
        assert_eq!(snap["season"]["name"], "spring");
        assert!(snap["crop_defs"].as_array().unwrap().len() >= 3);
        let saved = sim.save_json();
        let mut sim3 = Sim::new(99);
        sim3.load_json(&saved).unwrap();
        assert_eq!(sim3.growing_crop.get("44,44").map(|s| s.as_str()),
                   Some("potato"));
    }

    #[test]
    fn schedule_blocks_drive_sleep_work_recreation() {
        let mut sim = Sim::new(22);
        seed_stock(&mut sim);
        sim.set_schedule_preset(0, "default").unwrap();
        // 23:00 sleep block: pawn at sleep 80 heads to bed
        sim.tick = 3450;
        sim.pawns[0].sleep = 80.0; sim.pawns[0].hunger = 90.0;
        assert_eq!(sim.current_schedule(&sim.pawns[0].clone()), "sleep");
        assert_eq!(sim.utility_choice(&sim.pawns[0].clone()).as_deref(),
                   Some("core:sleep"));
        // flip that hour to work: no forced sleep, no relaxing
        sim.set_schedule(0, 23, "work").unwrap();
        sim.pawns[0].entertainment = 20.0; sim.pawns[0].belonging = 90.0;
        sim.pawns[0].hygiene = 90.0; sim.pawns[0].mood = 90.0;
        let choice = sim.utility_choice(&sim.pawns[0].clone());
        assert_ne!(choice.as_deref(), Some("core:sleep"));
        assert_ne!(choice.as_deref(), Some("core:relax"),
                   "work block does not relax: {choice:?}");
        // recreation block: relax/socialise, and logistics skips them
        sim.set_schedule(0, 23, "recreation").unwrap();
        let choice = sim.utility_choice(&sim.pawns[0].clone());
        assert!(matches!(choice.as_deref(),
            Some("core:relax") | Some("core:socialize")),
            "recreation choice: {choice:?}");
        for p in &mut sim.pawns { p.schedule = vec!["recreation".into(); 24]; }
        sim.spawn_item("wood", 3, 40, 40);
        sim.step();
        assert!(sim.pawns.iter().all(|p| p.job.as_ref()
            .map_or(true, |j| j.action_id != "core:haul")),
            "recreation pawns are not dispatched to haul");
        // night-owl preset + snapshot/save roundtrip
        sim.set_schedule_preset(1, "night_owl").unwrap();
        assert_eq!(sim.pawns[1].schedule_at(23), "work");
        assert_eq!(sim.pawns[1].schedule_at(12), "sleep");
        let snap = sim.snapshot();
        assert_eq!(snap["pawns"][1]["schedule"].as_array().unwrap().len(), 24);
        let saved = sim.save_json();
        let mut sim2 = Sim::new(1);
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.pawns[1].schedule_at(23), "work");
        assert!(sim.set_schedule(0, 24, "work").is_err());
        assert!(sim.set_schedule(0, 1, "party").is_err());
    }

    #[test]
    fn assign_bed_policies_allowed_area() {
        let mut sim = Sim::new(23);
        seed_stock(&mut sim);
        // bed assignment: owner reserved, others cannot take it
        sim.assign_bed(0, Some((48, 48))).unwrap();
        assert_eq!(sim.pawns[0].bed, Some((48, 48)));
        // targeted sleep on someone else's bed is rejected
        let r = sim.submit_intent(Intent { pawn_id: 1,
            action_id: "core:sleep".into(),
            params: serde_json::json!({"x": 48, "y": 48}),
            source: "player".into() });
        assert!(r.is_err(), "owned bed rejected for others: {r:?}");
        // owner sleeps in the assigned bed
        sim.pawns[0].sleep = 10.0;
        sim.submit_intent(Intent { pawn_id: 0,
            action_id: "core:sleep".into(),
            params: serde_json::json!({}), source: "l2".into() }).unwrap();
        assert_eq!((sim.pawns[0].job.as_ref().unwrap().tx,
                    sim.pawns[0].job.as_ref().unwrap().ty), (48, 48));
        // transferring the bed clears the previous owner
        sim.assign_bed(1, Some((48, 48))).unwrap();
        assert_eq!(sim.pawns[0].bed, None);
        assert_eq!(sim.pawns[1].bed, Some((48, 48)));
        let snap = sim.snapshot();
        let bed = snap["objects"].as_array().unwrap().iter()
            .find(|o| o["x"] == 48 && o["y"] == 48).unwrap();
        assert_eq!(bed["bed_owner"], 1);
        // diet policy: vegetarian pawn eats potato, not preserved food
        sim.spawn_item("preserved_food", 2, 50, 50);
        sim.spawn_item("potato", 2, 50, 50);
        sim.set_policy(2, "diet", "vegetarian").unwrap();
        sim.set_policy(2, "outfit", "warm").unwrap();
        sim.pawns[2].hunger = 20.0;
        sim.submit_intent(Intent { pawn_id: 2,
            action_id: "core:eat".into(),
            params: serde_json::json!({}), source: "l2".into() }).unwrap();
        assert_eq!(sim.pawns[2].job.as_ref().unwrap().carrying,
                   Some(("potato".to_string(), 1)));
        assert!(sim.set_policy(2, "diet", "keto").is_err());
        // allowed area: autonomous target outside is rejected,
        // direct player goto still works
        sim.set_allowed_area(2, Some((45, 45, 55, 55))).unwrap();
        assert!(sim.pawns[2].in_allowed_area(50, 50));
        assert!(!sim.pawns[2].in_allowed_area(10, 10));
        sim.pawns[2].job = None;
        // find a tree outside the area for an autonomous chop
        let tree = (0..sim.h).flat_map(|y| (0..sim.w).map(move |x| (x, y)))
            .find(|&(x, y)| sim.object_at(x, y) == Some(ObjKind::Tree)
                && !sim.pawns[2].in_allowed_area(x, y)).unwrap();
        let r = sim.submit_intent(Intent { pawn_id: 2,
            action_id: "core:chop".into(),
            params: serde_json::json!({"x": tree.0, "y": tree.1}),
            source: "l2".into() });
        assert!(r.is_err(), "outside allowed area: {r:?}");
        sim.order_goto(2, 46, 46).unwrap();
        // save/load keeps assign state
        let saved = sim.save_json();
        let mut sim2 = Sim::new(1);
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.pawns[1].bed, Some((48, 48)));
        assert_eq!(sim2.pawns[2].diet_policy, "vegetarian");
        assert_eq!(sim2.pawns[2].allowed_area, Some((45, 45, 55, 55)));
    }

    #[test]
    fn mining_depletes_node_and_skill_speeds_work() {
        let mut sim = Sim::new(24);
        sim.auto_l2 = false;
        // shrink one node to a single charge and designate it
        let idx = sim.resources.iter()
            .position(|r| r.kind == "stone").unwrap();
        sim.resources[idx].quantity = 1;
        sim.resources[idx].durability = 20;
        let (nx, ny) = (sim.resources[idx].x.floor() as i32,
                        sim.resources[idx].y.floor() as i32);
        // move a pawn next to it so the test is quick
        sim.pawns[0].x = nx; sim.pawns[0].y = (ny + 1).min(99);
        if let Some(a) = &mut sim.pawns[0].attr {
            a.skills.get_mut("gathering").unwrap().level = 20;
        }
        sim.designate("mine", nx, ny).unwrap();
        sim.run(300);
        assert!(!sim.resources.iter().any(|r|
            r.x.floor() as i32 == nx && r.y.floor() as i32 == ny),
            "depleted node removed");
        assert!(sim.has_event("resource_depleted", None),
            "depletion event emitted");
        assert!(!sim.designations.iter().any(|d|
            d.kind == "mine" && d.x == nx && d.y == ny),
            "mine designation cleared on depletion");
        // skill 20 gathering: yield bonus +2 over base 1
        let stone: i64 = sim.items.iter()
            .filter(|i| i.item == "stone").map(|i| i.count).sum();
        assert!(stone >= 3, "skill yield bonus: stone={stone}");
        // designating a depleted/absent node is rejected
        assert!(sim.designate("mine", nx, ny).is_err());
    }

    #[test]
    fn river_near_camp_deep_impassable_bank_fetchable() {
        for seed in [1u64, 7, 42, 99, 12345] {
            let sim = Sim::new(seed);
            let deep: Vec<(i32, i32)> = (0..100)
                .flat_map(|y| (0..100).map(move |x| (x, y)))
                .filter(|&(x, y)| sim.terrain_at(x, y)
                    == Terrain::DeepWater).collect();
            assert!(deep.len() >= 80,
                "seed {seed}: river band present, deep={}", deep.len());
            assert!(deep.iter().all(|&(x, y)| !sim.walkable_at(x, y)),
                "deep water impassable");
            // camp not flooded, bank reachable near stockpile
            assert_eq!(sim.terrain_at(50, 50), Terrain::Floor);
            let src = sim.find_water_source((50, 50), 0)
                .expect("water source exists");
            let d = (src.0 - 50).abs() + (src.1 - 50).abs();
            assert!(d <= 16, "seed {seed}: nearest source {src:?} d={d}");
            assert!(sim.is_water_source(src.0, src.1));
            // path exists from camp to a bank cell beside the source
            assert!(sim.next_step(50, 50, src.0, src.1).is_some(),
                "seed {seed}: bank reachable");
            assert!(sim.next_step(50, 50, 20, 20).is_some(),
                "seed {seed}: ford crossing to west bank exists");
            // nothing stands in water
            assert!(!(0..100).any(|y| (0..100).any(|x|
                matches!(sim.terrain_at(x, y),
                    Terrain::ShallowWater | Terrain::DeepWater)
                && sim.object_at(x, y).is_some())));
            let snap = sim.snapshot();
            assert!(snap["water"]["river_cells"].as_u64().unwrap() > 200);
        }
    }

    #[test]
    fn zero_stock_water_chain_fetches_and_purifies() {
        // Opening chain from zero: auto fetch (river) + auto purify
        // bill at the stove (pot in starting kit) -> clean water.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.load_characters(
            include_str!("../../mods/characters/characters.json"))
            .unwrap();
        assert_eq!(sim.stock_of("raw_water"), 0);
        assert_eq!(sim.stock_of("clean_water"), 0);
        sim.step();
        let fetchers = sim.pawns.iter().filter(|p| p.job.as_ref()
            .map_or(false, |j| j.action_id == "core:fetch_water"))
            .count();
        assert!(fetchers >= 1 && fetchers <= 3,
            "fetch dispatch bounded, not whole colony: {fetchers}");
        let mut saw_fetch = false;
        let mut saw_bill = false;
        for _ in 0..2400 {
            sim.step();
            saw_fetch |= sim.pawns.iter().any(|p| p.job.as_ref()
                .map_or(false, |j| j.action_id == "core:fetch_water"));
            saw_bill |= sim.bills.iter().any(|b|
                b.recipe_id == "purify_water" && b.auto);
            if sim.stock_of("clean_water") >= 4 { break; }
        }
        assert!(saw_fetch, "pawns dispatched to fetch raw water");
        assert!(saw_bill, "auto purify bill created");
        assert!(sim.stock_of("clean_water") >= 4,
            "clean water produced from zero stock: stock={:?}",
            sim.stock_map());
        assert!(sim.has_event("action_completed",
            Some(("action", "core:fetch_water"))));
    }

    #[test]
    fn well_buildable_and_nearest_source_wins() {
        let mut sim = Sim::new(42);
        sim.auto_l2 = false;
        // cost is stone blocks + planks (Hu 2026-12-29)
        let cost = blueprint_cost("well", false);
        assert_eq!(cost.get("stone_block"), Some(&4));
        assert_eq!(cost.get("plank"), Some(&2));
        assert!(BUILDABLE.contains(&"well"));
        // cannot dig in the river
        let (dx, dy) = (0..100).flat_map(|y| (0..100).map(move |x| (x, y)))
            .find(|&(x, y)| sim.terrain_at(x, y) == Terrain::DeepWater)
            .unwrap();
        assert!(sim.place_blueprint("well", dx, dy).is_err());
        // build a well beside camp: nearest source becomes the well
        sim.spawn_item("stone_block", 4, 50, 50);
        sim.spawn_item("plank", 2, 50, 50);
        sim.set_object(47, 50, None);
        let bid = sim.place_blueprint("well", 47, 50).unwrap();
        sim.auto_l2 = true;
        for _ in 0..3000 {
            sim.step();
            if sim.object_at(47, 50) == Some(ObjKind::Well) { break; }
        }
        assert_eq!(sim.object_at(47, 50), Some(ObjKind::Well),
            "well built from blueprint {bid}");
        assert!(!sim.walkable_at(47, 50), "well blocks its cell");
        assert_eq!(sim.find_water_source((50, 50), 0), Some((47, 50)),
            "nearest of river/well auto-selected");
        // designate fetch at the well: one trip, raw water arrives
        sim.designate("fetch_water", 47, 50).unwrap();
        let before = sim.stock_of("raw_water");
        for _ in 0..1200 {
            sim.step();
            if sim.stock_of("raw_water") > before
                && !sim.designations.iter().any(|d|
                    d.kind == "fetch_water") { break; }
        }
        assert!(sim.stock_of("raw_water") > before,
            "raw water fetched from well");
        assert!(!sim.designations.iter().any(|d|
            d.kind == "fetch_water"),
            "fetch designation completes after one trip");
    }

    #[test]
    fn direction_purify_expands_to_fetch_then_purify() {
        // Hu 2026-12-29: AI infers clean water is needed, but the
        // direction must connect to real work. Focus=purify with no
        // raw water must send the pawn fetching first, not stall on
        // missing_input.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        for p in &mut sim.pawns {
            p.schedule = schedule_preset("anything").unwrap();
            p.hunger = 95.0; p.sleep = 95.0; p.belonging = 80.0;
            p.entertainment = 80.0; p.hygiene = 80.0; p.safety = 80.0;
        }
        sim.spawn_item("food", 30, 50, 50);
        sim.set_direction(0, "direction.purify",
            Some("example.survival_workshop:purify_water".into()),
            "l3").unwrap();
        let eff = sim.direction_effect(&sim.pawns[0]);
        assert_eq!(eff["status"], "active",
            "not missing_input: {eff}");
        assert_eq!(eff["chain_step"], "core:fetch_water");
        let (action, via, _) =
            sim.utility_choice_ex(&sim.pawns[0].clone()).unwrap();
        assert_eq!(action, "core:fetch_water");
        assert!(via, "fetch is direction-driven");
        // integration: this pawn really fetches, then purifies
        let mut fetched = false;
        for _ in 0..3000 {
            sim.step();
            fetched |= sim.decisions.iter().any(|d| d.pawn_id == 0
                && d.action_id == "core:fetch_water"
                && d.direction_influence);
            if sim.stock_of("clean_water") >= 2 { break; }
        }
        assert!(fetched,
            "directed pawn fetched water: decisions={:?}",
            sim.decisions.iter().filter(|d| d.pawn_id == 0)
                .map(|d| (&d.action_id, &d.decided_by))
                .collect::<Vec<_>>());
        assert!(sim.stock_of("clean_water") >= 2,
            "chain reached clean water: stock={:?}", sim.stock_map());
    }

    #[test]
    fn direction_food_and_build_chains_expand() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        for p in &mut sim.pawns {
            p.schedule = schedule_preset("anything").unwrap();
            p.hunger = 95.0; p.sleep = 95.0; p.belonging = 80.0;
            p.entertainment = 80.0; p.hygiene = 80.0; p.safety = 80.0;
        }
        // food direction + ripe crop -> harvest, not berry gather
        sim.set_zone(45, 45, Some(ZoneKind::Growing));
        sim.crops.push(CropPlant { x: 45, y: 45,
            crop: "potato".into(), growth: 1.0, sown_tick: 0 });
        sim.set_direction(0, "direction.stockpile_food",
            Some("core:gather".into()), "l3").unwrap();
        let (action, via, target) =
            sim.utility_choice_ex(&sim.pawns[0].clone()).unwrap();
        assert_eq!(action, "core:harvest");
        assert_eq!(target, Some((45, 45)));
        assert!(via);
        // build direction + cabin blueprint, no wood/planks -> chop
        sim.place_prefab("cabin2", 60, 60, 0).unwrap();
        sim.set_direction(0, "direction.build",
            Some("core:build_wall".into()), "l3").unwrap();
        let eff = sim.direction_effect(&sim.pawns[0]);
        assert_eq!(eff["chain_step"], "core:chop", "{eff}");
        let (action, via, _) =
            sim.utility_choice_ex(&sim.pawns[0].clone()).unwrap();
        assert_eq!(action, "core:chop");
        assert!(via);
        // chain groups cover saw/deliver/build dispatch
        let groups = Sim::direction_chain_groups("core:build_wall");
        assert!(groups.contains(&"production")
            && groups.contains(&"construction")
            && groups.contains(&"hauling"));
    }

    #[test]
    fn old_save_dirty_water_migrates_to_raw_water() {
        let mut sim = Sim::new(42);
        sim.spawn_item("raw_water", 6, 50, 50);
        let saved = sim.save_json().replace("raw_water", "dirty_water");
        let mut sim2 = Sim::new(42);
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.stock_of("raw_water"), 6);
        assert_eq!(sim2.stock_of("dirty_water"), 0);
    }

    #[test]
    fn production_blockages_surface_in_material_alerts() {
        // Hu 2026-12-29: purify bill blocked on missing raw water
        // showed in the queue but not in the top-right alerts.
        let mut sim = Sim::new(42);
        sim.auto_l2 = false;
        sim.add_bill("purify_water", "count", 3).unwrap();
        let alerts = sim.material_alerts();
        let a = alerts.as_array().unwrap().iter()
            .find(|a| a["kind"] == "bill").expect("bill alert");
        assert_eq!(a["item"], "raw_water");
        assert_eq!(a["label"], "purify_water");
        assert_eq!(a["missing"], 6); // 3 batches x 2 raw, stock 0
        assert_eq!(a["blocked"], "missing_input:raw_water");
        // missing tool
        sim.spawn_item("raw_water", 10, 50, 50);
        sim.deduct("pot", 1);
        let alerts = sim.material_alerts();
        assert!(alerts.as_array().unwrap().iter().any(|a|
            a["kind"] == "bill_tool" && a["item"] == "pot"),
            "tool alert: {alerts}");
        // missing station
        sim.spawn_item("pot", 1, 50, 50);
        sim.set_object(51, 50, None); // stove gone, no workbench
        let alerts = sim.material_alerts();
        assert!(alerts.as_array().unwrap().iter().any(|a|
            a["kind"] == "bill_station" && a["item"] == "stove"),
            "station alert: {alerts}");
        // suspended bill: player choice, no alert
        let id = sim.bills[0].id;
        sim.set_bill_suspended(id, true).unwrap();
        assert!(!sim.material_alerts().as_array().unwrap().iter()
            .any(|a| a["label"] == "purify_water"));
        // snapshot carries the alerts for the top-right panel
        sim.set_bill_suspended(id, false).unwrap();
        assert!(sim.snapshot()["material_alerts"].as_array().unwrap()
            .iter().any(|a| a["kind"] == "bill_station"));
    }

    #[test]
    fn commander_dialogue_request_promise_refusal_and_coverage() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.locale = Locale::new("zh-Hant");
        for p in &mut sim.pawns {
            p.hunger = 90.0; p.sleep = 90.0; p.mood = 70.0;
            p.belonging = 80.0; p.entertainment = 80.0;
        }
        // request: accepted, direction set (chain expands to fetch)
        let r = sim.send_player_message(0, "請去取水補淨水").unwrap();
        assert_eq!(r["accepted"], true, "{r}");
        assert_eq!(r["kind"], "request");
        assert_eq!(sim.pawns[0].direction.as_ref().unwrap()
            .focus_action.as_deref(), Some("core:fetch_water"));
        assert!(sim.pawns[0].player_trust > 0.0);
        assert_eq!(sim.player_dialogue.len(), 2);
        // promise: structured commitment to the commander
        let r = sim.send_player_message(1,
            "答應我今天把淨水補滿").unwrap();
        assert_eq!(r["accepted"], true, "{r}");
        assert_eq!(sim.player_commitments.len(), 1);
        assert_eq!(sim.player_commitments[0].status,
            CommitmentStatus::Pending);
        // fulfilment moves commander trust
        let trust_before = sim.pawns[1].player_trust;
        sim.on_action_completed(1,
            "example.survival_workshop:purify_water");
        assert_eq!(sim.player_commitments[0].status,
            CommitmentStatus::Fulfilled);
        assert!(sim.pawns[1].player_trust >= trust_before + 10.0);
        // refusal: starving/exhausted pawn refuses work request
        sim.pawns[2].hunger = 5.0; sim.pawns[2].sleep = 5.0;
        sim.pawns[2].mood = 10.0;
        let dir_before = sim.pawns[2].direction.clone()
            .map(|d| d.focus_action);
        let r = sim.send_player_message(2, "請去砍樹").unwrap();
        assert_eq!(r["accepted"], false, "{r}");
        assert!(r["reply"].as_str().unwrap().contains("餓"));
        assert_eq!(sim.pawns[2].direction.clone()
            .map(|d| d.focus_action), dir_before,
            "refusal must not change direction");
        // coverage: far from camp, no terminal -> unreachable;
        // terminal LAN extends reach
        sim.pawns[2].x = 5; sim.pawns[2].y = 5;
        sim.pawns[2].hunger = 90.0; sim.pawns[2].sleep = 90.0;
        assert_eq!(sim.comm_coverage(&sim.pawns[2]), "none");
        assert!(sim.send_player_message(2, "你好").is_err());
        sim.set_object(6, 5, Some(ObjKind::Terminal));
        sim.terminals.push((6, 5)); sim.has_terminal = true;
        assert_eq!(sim.comm_coverage(&sim.pawns[2]), "terminal");
        let aff_before = sim.pawns[2].player_affection;
        let r = sim.send_player_message(2, "辛苦了，謝謝你").unwrap();
        assert_eq!(r["kind"], "friendly");
        assert!(sim.pawns[2].player_affection > aff_before);
        // snapshot carries dialogue + coverage for the window
        let snap = sim.snapshot();
        assert!(!snap["player_dialogue"].as_array().unwrap().is_empty());
        assert_eq!(snap["pawns"][2]["comm_coverage"], "terminal");
        // save/load keeps dialogue + relationship
        let saved = sim.save_json();
        let mut sim2 = Sim::new(42);
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.player_dialogue.len(),
            sim.player_dialogue.len());
        assert_eq!(sim2.pawns[0].player_trust,
            sim.pawns[0].player_trust);
    }

    #[test]
    fn survival_crisis_suppresses_idle_chat() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.load_characters(
            include_str!("../../mods/characters/characters.json"))
            .unwrap();
        // opening: no clean water, no food -> crisis
        assert_eq!(sim.stock_of("clean_water"), 0);
        for i in 0..sim.pawns.len() {
            sim.pawns[i].belonging = 5.0;
            sim.pawns[i].entertainment = 5.0;
            sim.pawns[i].direction = None;
            let choice = sim.utility_choice(&sim.pawns[i].clone());
            assert!(choice.as_deref() != Some("core:relax"),
                "no relaxing in crisis: {choice:?}");
            assert!(choice.as_deref() != Some("core:socialize"),
                "survival work outranks chat in crisis: {choice:?}");
        }
        assert_eq!(sim.pick_social_topic(0, Some(1)),
                   "topic.water_shortage");
        // stocks restored -> socialising allowed again
        sim.spawn_item("clean_water", 6, 50, 50);
        sim.spawn_item("food", 9, 50, 50);
        sim.pawns[0].belonging = 5.0;
        sim.pawns[0].entertainment = 80.0;
        sim.pawns[0].hunger = 80.0;
        sim.pawns[0].sleep = 80.0;
        assert_eq!(sim.utility_choice(&sim.pawns[0].clone()).as_deref(),
                   Some("core:socialize"));
    }

    #[test]
    fn commander_dialogue_ai_reply_keeps_decided_outcome() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.set_ai_config(AiConfig { enabled: true,
            model: "mock-model".into(), ..Default::default() })
            .unwrap();
        sim.pawns[0].hunger = 90.0; sim.pawns[0].sleep = 90.0;
        sim.pawns[0].mood = 70.0;
        let r = sim.send_player_message(0, "請專注淨水").unwrap();
        assert_eq!(r["ai_queued"], true);
        assert_eq!(r["accepted"], true);
        let req = sim.ai_requests.iter()
            .find(|q| q.kind == "player_dialogue").unwrap().clone();
        assert!(req.detail.contains("accepted=true"));
        let payload = sim.ai_payload(&req);
        assert_eq!(payload.kind, "player_dialogue");
        let prompt = payload.messages[1]["content"].as_str().unwrap();
        assert!(prompt.contains("請專注淨水"));
        assert!(prompt.contains("accepted=true"));
        sim.apply_ai_result(req.id,
            Ok("收到，指揮官，淨水交給我。"), "mock-model").unwrap();
        assert!(sim.player_dialogue.iter().any(|e|
            e.source == "ai" && e.text.contains("淨水交給我")));
        // AI failure: template reply stands
        let r = sim.send_player_message(0, "你還好嗎").unwrap();
        assert_eq!(r["kind"], "status");
        let req = sim.ai_requests.iter()
            .find(|q| q.kind == "player_dialogue").unwrap().clone();
        sim.apply_ai_result(req.id, Err("timeout"), "mock").unwrap();
        assert!(sim.ai_audit.iter().any(|a|
            a.reason == "player_dialogue" && a.status == "fallback"));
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
        // commander promises: fulfilment builds trust with the player
        let mut done = vec![];
        for c in &mut self.player_commitments {
            if c.status == CommitmentStatus::Pending
                && c.pawn_id == pawn_id && c.action_id == action_id
                && self.tick <= c.deadline_tick {
                c.status = CommitmentStatus::Fulfilled;
                done.push(c.id);
            }
        }
        for cid in done {
            if let Some(p) = self.pawns.iter_mut()
                .find(|p| p.id == pawn_id) {
                p.player_trust = (p.player_trust + 10.0).min(100.0);
                p.player_affection =
                    (p.player_affection + 5.0).min(100.0);
            }
            self.emit("player_commitment_fulfilled", Some(pawn_id),
                      &[("commitment", cid.to_string())]);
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
        let mut breached = vec![];
        for c in &mut self.player_commitments {
            if c.status == CommitmentStatus::Pending
                && self.tick > c.deadline_tick {
                c.status = CommitmentStatus::Breached;
                breached.push((c.pawn_id, c.id));
            }
        }
        for (pawn_id, cid) in breached {
            if let Some(p) = self.pawns.iter_mut()
                .find(|p| p.id == pawn_id) {
                p.player_trust = (p.player_trust - 10.0).max(-100.0);
                p.player_affection =
                    (p.player_affection - 5.0).max(-100.0);
            }
            self.emit("player_commitment_breached", Some(pawn_id),
                      &[("commitment", cid.to_string())]);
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
                work_priorities: default_work_priorities(), job_queue: vec![],
                schedule: if d.traits.iter().any(|t| t == "night_owl") {
                    schedule_preset("night_owl").unwrap()
                } else { default_schedule() },
                bed: None, outfit_policy: default_policy(),
                diet_policy: default_policy(), allowed_area: None,
                last_speech: None, last_topic: String::new(), last_chat_tick: 0, player_affection: 0.0, player_trust: 0.0,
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
        // L3 trigger wiring (five triggers, spec): mood breakdown and
        // major events queue a direction refresh. Morning / commitment
        // due are swept in step(); manual comes from the player.
        // Queueing only -- HTTP happens in the host, never in step().
        if self.ai_config.enabled {
            match kind {
                "mood_critical" => if let Some(pid) = pawn_id {
                    self.queue_ai_trigger(pid, "mood_breakdown", "mood_critical", false);
                },
                "commitment_breached" | "commitment_fulfilled" => {
                    if let Some(pid) = pawn_id {
                        self.queue_ai_trigger(pid, "commitment", kind, false);
                    }
                    if let Some(other) = params.iter()
                        .find(|(k, _)| *k == "promisee")
                        .and_then(|(_, v)| v.parse::<u32>().ok()) {
                        self.queue_ai_trigger(other, "commitment", kind, false);
                    }
                }
                "tech_unlocked" => {
                    let ids: Vec<u32> = self.pawns.iter()
                        .filter(|q| q.alive).map(|q| q.id).collect();
                    for pid in ids {
                        self.queue_ai_trigger(pid, "major_event", kind, false);
                    }
                }
                "pawn_starved" => {
                    // only witnesses nearby learn of it (knowledge boundary)
                    if let Some(dead) = pawn_id.and_then(|pid|
                        self.pawns.iter().find(|q| q.id == pid)
                            .map(|q| (q.x, q.y))) {
                        let ids: Vec<u32> = self.pawns.iter()
                            .filter(|q| q.alive && Some(q.id) != pawn_id
                                && (q.x - dead.0).abs() + (q.y - dead.1).abs() <= 12)
                            .map(|q| q.id).collect();
                        for pid in ids {
                            self.queue_ai_trigger(pid, "major_event", kind, false);
                        }
                    }
                }
                _ => {}
            }
        }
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
            let kind_key = format!("event.{}", e.kind);
            let kind = self.locale.tr(&kind_key);
            let kind = if kind == kind_key { e.kind.clone() } else { kind };
            return format!("tick {} {} {}", e.tick, kind, ps.join(" "));
        }
        s = s.replace("{tick}", &e.tick.to_string());
        if let Some(pid) = e.pawn_id {
            if let Some(p) = self.pawns.iter().find(|p| p.id == pid) {
                s = s.replace("{pawn}", &p.name);
            }
        }
        for (k, v) in &e.params {
            // param values are ids/keys: translate through locale tables
            // (action./structure./item./recipe./goal keys), fallback raw
            let key = match k.as_str() {
                "action" => Some(format!("action.{}", v.replace(':', "."))),
                "structure" => Some(format!("structure.{v}")),
                "item" => Some(format!("item.{v}")),
                "recipe" => Some(format!("recipe.{v}")),
                "crop" => Some(format!("crop.{v}")),
                "goal" | "topic" => Some(v.clone()),
                "source" => Some(format!("decision.{v}")),
                _ => None,
            };
            let text = key.map(|key| {
                let t = self.locale.tr(&key);
                if t == key { v.clone() } else { t }
            }).unwrap_or_else(|| v.clone());
            s = s.replace(&format!("{{{k}}}"), &text);
        }
        s
    }
}

// ---------- direction layer (AI sets direction, sim walks, player intervenes) ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Direction {
    pub goal_key: String,          // i18n key, or AI free-text goal in player language
    pub focus_action: Option<String>, // action the L2 should bias toward
    pub source: String,            // "l3" | "player" | "default"
    pub set_tick: u64,
    /// AI rationale / raw-response summary / trigger, for audit.
    #[serde(default)] pub rationale: String,
    #[serde(default)] pub raw_summary: String,
    #[serde(default)] pub trigger: String,
    #[serde(default)] pub model: String,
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
                                       source: source.into(), set_tick: self.tick,
                                       rationale: String::new(), raw_summary: String::new(),
                                       trigger: String::new(), model: String::new() });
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
    #[serde(default)] pub ai_summary: String,
    /// True when the direction focus actually drove this choice
    /// (not merely coincided with a need choice of the same action).
    #[serde(default)] pub direction_influence: bool,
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

/// Colony-wide work designation (RimWorld Orders tool): the player
/// publishes work to everyone; idle pawns pick it up in Work-panel
/// priority order. kind: chop | gather | mine | haul. Demolish and
/// build designations reuse demolish_orders / blueprints storage.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Designation {
    pub id: u32,
    pub kind: String,
    pub x: i32, pub y: i32,
    #[serde(default)] pub stack_id: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Blueprint {
    pub id: u32, pub x: i32, pub y: i32,
    pub structure: String, // "wall" | "floor" | "door" | ...
    pub needs: BTreeMap<String, i64>,
    pub delivered: BTreeMap<String, i64>,
    pub work_left: u32,
    /// Total construction work (progress bar denominator).
    #[serde(default)] pub work_total: u32,
    pub done: bool,
    /// Cancelled by the player (delivered materials refunded).
    #[serde(default)] pub cancelled: bool,
    /// Relocation blueprint: furniture is picked up at move_from and
    /// reinstalled here, no material needs (RW reinstall).
    #[serde(default)] pub move_from: Option<(i32, i32)>,
    /// Prefab group this cell belongs to (None = single blueprint).
    #[serde(default)] pub group_id: Option<u32>,
    #[serde(default)] pub prefab: Option<String>,
}

/// Material cost of one blueprint cell. Single blueprints use raw wood;
/// prefab (cabin) cells use planks, which the production queue makes
/// from wood with a saw (1 wood -> 3 planks), so a cabin is mostly
/// plank cost only (parts have no source until mining lands).
pub fn blueprint_cost(structure: &str, prefab: bool) -> BTreeMap<String, i64> {
    let m = |pairs: &[(&str, i64)]| pairs.iter()
        .map(|(k, v)| (k.to_string(), *v)).collect();
    if prefab {
        return match structure {
            "floor" => m(&[("plank", 1)]),
            "wall" | "wall_wood" => m(&[("plank", 2)]),
            "door" => m(&[("plank", 3)]),
            "bed" => m(&[("plank", 4)]),
            "table" => m(&[("plank", 3)]),
            "chair" => m(&[("plank", 1)]),
            "lamp" => m(&[("plank", 2)]),
            "heater" => m(&[("plank", 3)]),
            "water_tank" => m(&[("plank", 3)]),
            "stockpile" => m(&[]),
            _ => m(&[("plank", 2)]),
        };
    }
    // Single furniture uses the same plank costs as prefab cells, so
    // Architect singles and the cabin agree; lamp/heater need no parts
    // (parts have no source until mining lands).
    match structure {
        "terminal" => m(&[("parts", 2), ("wood", 1)]),
        "floor" | "road" => m(&[("wood", 1)]),
        "door" => m(&[("plank", 3)]),
        "workbench" => m(&[("plank", 6)]),
        "research_bench" => m(&[("plank", 6)]),
        "stove" => m(&[("plank", 4)]),
        "crafting_bench" => m(&[("plank", 6)]),
        "bed" => m(&[("plank", 4)]),
        "table" => m(&[("plank", 3)]),
        "chair" => m(&[("plank", 1)]),
        "lamp" => m(&[("plank", 2)]),
        "heater" => m(&[("plank", 3)]),
        "water_tank" => m(&[("plank", 3)]),
        // well: stone-block lining + plank cover/frame (Hu 2026-12-29)
        "well" => m(&[("stone_block", 4), ("plank", 2)]),
        "stockpile" | "growing" => m(&[]),
        "wall" | "wall_wood" => m(&[("wood", 2)]),
        "wall_stone" => m(&[("stone_block", 2)]),
        "wall_metal" => m(&[("steel", 2)]),
        _ => m(&[("wood", 2)]),
    }
}
pub fn blueprint_work(structure: &str) -> u32 {
    match structure {
        "stockpile" | "growing" => 10, "floor" | "road" => 30, "chair" => 40,
        "lamp" => 40, "table" => 60, "door" => 60,
        "wall" | "wall_wood" => 60, "wall_metal" => 75, "wall_stone" => 90,
        "bed" => 80, "heater" => 80, "water_tank" => 80, "stove" => 80,
        "well" => 120,
        _ => 120,
    }
}
fn blueprint_layer(structure: &str) -> &'static str {
    match structure {
        "floor" | "road" => "terrain",
        "stockpile" | "growing" => "zone",
        _ => "object",
    }
}
/// Structures the player can place as single blueprints (Architect).
pub const BUILDABLE: &[&str] = &["wall_wood", "wall_stone", "wall_metal",
    "floor", "road", "door", "terminal",
    "workbench", "research_bench", "stove", "crafting_bench",
    "bed", "table", "chair", "lamp", "heater", "water_tank", "well",
    "stockpile", "growing"];
pub fn structure_kind(structure: &str) -> Option<ObjKind> {
    match structure {
        "wall" | "wall_wood" | "wall_stone" | "wall_metal" => Some(ObjKind::Wall),
        "bed" => Some(ObjKind::Bed),
        "workbench" => Some(ObjKind::Workbench),
        "research_bench" => Some(ObjKind::ResearchBench),
        "stove" => Some(ObjKind::Stove),
        "crafting_bench" => Some(ObjKind::CraftingBench),
        "terminal" => Some(ObjKind::Terminal),
        "door" => Some(ObjKind::Door), "table" => Some(ObjKind::Table),
        "chair" => Some(ObjKind::Chair), "lamp" => Some(ObjKind::Lamp),
        "heater" => Some(ObjKind::Heater),
        "water_tank" => Some(ObjKind::WaterTank),
        "well" => Some(ObjKind::Well),
        _ => None,
    }
}
pub fn kind_structure(kind: ObjKind) -> &'static str {
    match kind {
        ObjKind::Tree => "tree", ObjKind::BerryBush => "berry_bush",
        ObjKind::Wall => "wall",
        ObjKind::Bed => "bed", ObjKind::Workbench => "workbench",
        ObjKind::ResearchBench => "research_bench",
        ObjKind::Stove => "stove",
        ObjKind::CraftingBench => "crafting_bench",
        ObjKind::Terminal => "terminal", ObjKind::Door => "door",
        ObjKind::Table => "table", ObjKind::Chair => "chair",
        ObjKind::Lamp => "lamp", ObjKind::Heater => "heater",
        ObjKind::WaterTank => "water_tank",
        ObjKind::Well => "well",
    }
}
/// Furniture that can be relocated as-is (not trees/walls/doors).
pub fn is_movable(kind: ObjKind) -> bool {
    matches!(kind, ObjKind::Bed | ObjKind::Workbench
        | ObjKind::ResearchBench | ObjKind::Stove
        | ObjKind::CraftingBench | ObjKind::Table
        | ObjKind::Chair | ObjKind::Lamp | ObjKind::Heater
        | ObjKind::WaterTank | ObjKind::Terminal)
}
/// Single-blueprint catalogue for clients (Architect menu + costs);
/// the client renders this instead of carrying its own price list.
/// Architect menu category (RimWorld Architect tabs).
pub fn blueprint_category(structure: &str) -> &'static str {
    match structure {
        "wall_wood" | "wall_stone" | "wall_metal" | "door"
        | "floor" | "road" => "structure",
        "bed" | "table" | "chair" => "furniture",
        "workbench" | "research_bench" | "stove" | "crafting_bench"
        | "water_tank" | "well" => "production",
        "lamp" | "heater" | "terminal" => "power",
        "stockpile" | "growing" => "zone",
        _ => "structure",
    }
}
pub fn blueprint_defs() -> serde_json::Value {
    serde_json::Value::Array(BUILDABLE.iter().map(|st| serde_json::json!({
        "structure": st, "layer": blueprint_layer(st),
        "category": blueprint_category(st),
        "material": wall_material(st),
        "durability": wall_material(st).map(wall_durability),
        "needs": blueprint_cost(st, false), "work": blueprint_work(st),
    })).collect())
}

/// Prefab blueprint definition: a multi-cell layout placed in one click.
/// Cells are (dx, dy, structure) in the unrotated footprint.
pub struct PrefabDef {
    pub id: &'static str,
    pub name_key: &'static str,
    pub w: i32, pub h: i32,
    pub cells: Vec<(i32, i32, &'static str)>,
}
/// Default 2-person cabin, 7x5: plank floor, walls + door (south),
/// 2 beds, table + 2 chairs, lamp, heater, water tank, stockpile zone.
/// Interior is 5x3; door cell is passable so construction can proceed
/// inside after the perimeter closes.
pub fn cabin_def() -> PrefabDef {
    let mut cells = vec![];
    for y in 0..5 { for x in 0..7 {
        let perimeter = x == 0 || x == 6 || y == 0 || y == 4;
        if perimeter {
            cells.push((x, y, if x == 3 && y == 4 { "door" } else { "wall" }));
        } else {
            cells.push((x, y, "floor"));
        }
    }}
    // living furniture on the interior floor
    cells.push((1, 1, "bed"));
    cells.push((5, 1, "bed"));
    cells.push((3, 1, "heater"));
    cells.push((1, 2, "chair"));
    cells.push((2, 2, "table"));
    cells.push((3, 2, "chair"));
    cells.push((4, 2, "lamp"));
    cells.push((5, 2, "water_tank"));
    cells.push((1, 3, "stockpile"));
    cells.push((2, 3, "stockpile"));
    PrefabDef { id: "cabin2", name_key: "prefab.cabin2", w: 7, h: 5, cells }
}
pub fn prefab_def(id: &str) -> Option<PrefabDef> {
    match id { "cabin2" => Some(cabin_def()), _ => None }
}
/// Prefab catalogue for clients (preview layout + total material cost).
pub fn prefab_defs() -> serde_json::Value {
    let d = cabin_def();
    let mut total: BTreeMap<String, i64> = BTreeMap::new();
    for (_, _, st) in &d.cells {
        for (k, v) in blueprint_cost(st, true) { *total.entry(k).or_insert(0) += v; }
    }
    serde_json::json!([{
        "id": d.id, "name_key": d.name_key, "w": d.w, "h": d.h,
        "cells": d.cells.iter().map(|(x, y, st)| serde_json::json!(
            {"dx": x, "dy": y, "structure": st})).collect::<Vec<_>>(),
        "total_needs": total,
    }])
}
fn rotate_cell(dx: i32, dy: i32, w: i32, h: i32, rot: u32) -> (i32, i32, i32, i32) {
    match rot % 4 {
        1 => (h - 1 - dy, dx, h, w),
        2 => (w - 1 - dx, h - 1 - dy, w, h),
        3 => (dy, w - 1 - dx, h, w),
        _ => (dx, dy, w, h),
    }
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
    fn blueprint_cell_free(&self, structure: &str, x: i32, y: i32,
                           allow_tree: bool) -> Result<bool, String> {
        // Ok(true) = place, Ok(false) = already satisfied, skip (prefab)
        if !self.in_bounds(x, y) { return Err("blueprint out of bounds".into()); }
        if self.blueprints.iter().any(|b| !b.done && b.x == x && b.y == y
            && blueprint_layer(&b.structure) == blueprint_layer(structure)) {
            return Err("blueprint already planned on this layer".into());
        }
        if self.terrain_at(x, y) == Terrain::DeepWater {
            return Err("cannot build on deep water".into());
        }
        if structure == "well"
            && self.terrain_at(x, y) == Terrain::ShallowWater {
            return Err("well must be dug on land, not in shallow water"
                .into());
        }
        match blueprint_layer(structure) {
            "terrain" => {
                if (structure == "floor" && self.terrain_at(x, y) == Terrain::Floor)
                    || (structure == "road" && self.terrain_at(x, y) == Terrain::Road) {
                    return Ok(false);
                }
                match self.object_at(x, y) {
                    None => Ok(true),
                    Some(ObjKind::Tree | ObjKind::BerryBush) if allow_tree => Ok(true),
                    _ => Err("floor/road blueprint needs a cell without an object".into()),
                }
            }
            "zone" => {
                let want = if structure == "growing" {
                    ZoneKind::Growing } else { ZoneKind::Stockpile };
                if self.zone_at(x, y) == Some(want) { return Ok(false); }
                Ok(true)
            }
            _ => match self.object_at(x, y) {
                None => Ok(true),
                Some(ObjKind::Tree | ObjKind::BerryBush) if allow_tree => Ok(true),
                _ => Err("blueprint needs a cell without an object".into()),
            },
        }
    }
    fn push_blueprint(&mut self, structure: &str, x: i32, y: i32,
                      group_id: Option<u32>, prefab: Option<String>) -> u32 {
        let id = self.blueprints.len() as u32;
        self.blueprints.push(Blueprint { id, x, y, structure: structure.into(),
            needs: blueprint_cost(structure, prefab.is_some()),
            delivered: BTreeMap::new(), work_left: blueprint_work(structure),
            work_total: blueprint_work(structure),
            done: false, cancelled: false, move_from: None, group_id, prefab });
        id
    }
    pub fn place_blueprint(&mut self, structure: &str, x: i32, y: i32) -> Result<u32, String> {
        // legacy "wall" = wood wall (old saves/tests); Architect
        // offers wall_wood/wall_stone/wall_metal explicitly
        if !BUILDABLE.contains(&structure) && structure != "wall" {
            return Err(format!("unknown structure {structure}"));
        }
        if !self.blueprint_cell_free(structure, x, y, true)? {
            return Err("already there".into());
        }
        let id = self.push_blueprint(structure, x, y, None, None);
        self.emit("blueprint_placed", None, &[("structure", structure.into())]);
        Ok(id)
    }
    /// Order furniture relocation: creates a no-material blueprint at
    /// the destination; an idle pawn picks the object up at (fx,fy)
    /// and reinstalls it at (tx,ty), durability preserved. The
    /// destination cell is reserved by the pending blueprint, the
    /// source by the mover's exclusive job.
    pub fn order_move_object(&mut self, fx: i32, fy: i32,
                             tx: i32, ty: i32) -> Result<u32, String> {
        let kind = self.object_at(fx, fy)
            .ok_or_else(|| "no object at source".to_string())?;
        if !is_movable(kind) {
            return Err(format!("{} cannot be moved", kind_structure(kind)));
        }
        if (fx, fy) == (tx, ty) { return Err("already there".into()); }
        if self.blueprints.iter().any(|b| !b.done
            && b.move_from == Some((fx, fy))) {
            return Err("move already ordered for this object".into());
        }
        let structure = kind_structure(kind);
        if !self.blueprint_cell_free(structure, tx, ty, false)? {
            return Err("destination occupied".into());
        }
        let id = self.blueprints.len() as u32;
        self.blueprints.push(Blueprint { id, x: tx, y: ty,
            structure: structure.into(), needs: BTreeMap::new(),
            delivered: BTreeMap::new(), work_left: 40, work_total: 40,
            done: false, cancelled: false,
            move_from: Some((fx, fy)), group_id: None, prefab: None });
        self.emit("move_ordered", None, &[("structure", structure.into())]);
        Ok(id)
    }
    /// Player goto order (right-click ground with a pawn selected):
    /// the pawn walks onto the cell. Recorded as a player decision.
    pub fn order_goto(&mut self, pawn_id: u32, x: i32, y: i32)
        -> Result<(), String> {
        let pi = self.pawns.iter().position(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        if !self.in_bounds(x, y) { return Err("goto out of bounds".into()); }
        if !self.walkable_at(x, y) {
            return Err("goto target is not walkable".into());
        }
        self.pawns[pi].job = Some(Job { action_id: "core:goto".into(),
            tx: x, ty: y, work_left: 0, stack_id: None, blueprint_id: None,
            bill_id: None, carrying: None, carrying_object: None,
            carrying_state: None, phase: 0, work_acc: 0.0 });
        let p = &self.pawns[pi];
        self.decisions.push(DecisionRecord {
            tick: self.tick, pawn_id, action_id: "core:goto".into(),
            reason_key: "decision.player".into(),
            direction_goal: p.direction.as_ref().map(|d| d.goal_key.clone()),
            hunger: p.hunger, sleep: p.sleep, mood: p.mood,
            decided_by: "player".into(), ai_summary: String::new(),
            direction_influence: false,
        });
        self.log.push(LogEntry { tick: self.tick, intent: Intent {
            pawn_id, action_id: "core:goto".into(),
            params: serde_json::json!({"x": x, "y": y}),
            source: "player".into() } });
        Ok(())
    }
    /// Set one schedule hour (Schedule panel).
    pub fn set_schedule(&mut self, pawn_id: u32, hour: usize,
                        kind: &str) -> Result<(), String> {
        if hour >= 24 { return Err("hour must be 0..24".into()); }
        if !SCHEDULE_KINDS.contains(&kind) {
            return Err(format!("unknown schedule kind {kind}"));
        }
        let p = self.pawns.iter_mut()
            .find(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        if p.schedule.len() != 24 { p.schedule = default_schedule(); }
        p.schedule[hour] = kind.into();
        Ok(())
    }
    pub fn set_schedule_preset(&mut self, pawn_id: u32, preset: &str)
        -> Result<(), String> {
        let sched = schedule_preset(preset)
            .ok_or_else(|| format!("unknown schedule preset {preset}"))?;
        let p = self.pawns.iter_mut()
            .find(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        p.schedule = sched;
        Ok(())
    }
    /// Assign (or clear) a pawn's bed. One owner per bed: assigning
    /// a bed another pawn owns transfers it.
    pub fn assign_bed(&mut self, pawn_id: u32,
                      bed: Option<(i32, i32)>) -> Result<(), String> {
        if let Some((x, y)) = bed {
            if self.object_at(x, y) != Some(ObjKind::Bed) {
                return Err(format!("no bed at {x},{y}"));
            }
            for q in &mut self.pawns {
                if q.id != pawn_id && q.bed == bed { q.bed = None; }
            }
        }
        let p = self.pawns.iter_mut()
            .find(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        p.bed = bed;
        self.emit("bed_assigned", Some(pawn_id),
                  &[("bed", bed.map(|(x, y)| format!("{x},{y}"))
                      .unwrap_or_default())]);
        Ok(())
    }
    pub fn set_policy(&mut self, pawn_id: u32, which: &str,
                      policy: &str) -> Result<(), String> {
        let ok = match which {
            "outfit" => matches!(policy,
                "anything" | "work" | "warm" | "light"),
            "diet" => matches!(policy,
                "anything" | "fresh" | "preserved" | "vegetarian"),
            _ => return Err(format!("unknown policy {which}")),
        };
        if !ok { return Err(format!("unknown {which} policy {policy}")); }
        let p = self.pawns.iter_mut()
            .find(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        if which == "outfit" { p.outfit_policy = policy.into(); }
        else { p.diet_policy = policy.into(); }
        Ok(())
    }
    /// Set/clear the allowed-area rectangle. A current autonomous
    /// job whose target falls outside is cancelled (holds released);
    /// direct player goto orders are left alone.
    pub fn set_allowed_area(&mut self, pawn_id: u32,
        area: Option<(i32, i32, i32, i32)>) -> Result<(), String> {
        let pi = self.pawns.iter()
            .position(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        self.pawns[pi].allowed_area = area.map(|(x1, y1, x2, y2)| (
            x1.min(x2).clamp(0, self.w - 1),
            y1.min(y2).clamp(0, self.h - 1),
            x1.max(x2).clamp(0, self.w - 1),
            y1.max(y2).clamp(0, self.h - 1)));
        if let Some(j) = self.pawns[pi].job.clone() {
            if j.action_id != "core:goto"
                && !self.pawns[pi].in_allowed_area(j.tx, j.ty) {
                let _ = self.cancel_pawn_job(pawn_id);
            }
        }
        Ok(())
    }
    /// Choose the crop for growing-zone cells in a rectangle (the
    /// clicked cell if no rect). Existing plants keep growing; the
    /// new crop applies to the next sowing.
    pub fn set_growing_crop(&mut self, crop: &str, x1: i32, y1: i32,
                            x2: i32, y2: i32) -> Result<usize, String> {
        crop_def(crop).ok_or_else(|| format!("unknown crop {crop}"))?;
        let mut n = 0;
        for y in y1.min(y2)..=y1.max(y2) {
            for x in x1.min(x2)..=x1.max(x2) {
                if self.zone_at(x, y) == Some(ZoneKind::Growing) {
                    self.growing_crop.insert(
                        format!("{x},{y}"), crop.into());
                    n += 1;
                }
            }
        }
        if n == 0 { return Err("no growing zone cells there".into()); }
        Ok(n)
    }
    /// Shared JSON command for Schedule / Assign / crop choice
    /// (HTTP endpoints + WASM cmd both delegate here).
    pub fn apply_assign_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let pawn_id = v["pawn_id"].as_u64().unwrap_or(0) as u32;
        let gi = |k: &str| v[k].as_i64().unwrap_or(0) as i32;
        match v["type"].as_str().unwrap_or("") {
            "schedule" => {
                if let Some(preset) = v["preset"].as_str() {
                    self.set_schedule_preset(pawn_id, preset)?;
                } else {
                    self.set_schedule(pawn_id,
                        v["hour"].as_u64().unwrap_or(0) as usize,
                        v["kind"].as_str().unwrap_or(""))?;
                }
                Ok(serde_json::json!({}))
            }
            "assign" => {
                match v["op"].as_str().unwrap_or("") {
                    "bed" => {
                        let bed = if v["clear"].as_bool().unwrap_or(false) {
                            None
                        } else { Some((gi("x"), gi("y"))) };
                        self.assign_bed(pawn_id, bed)?;
                    }
                    "policy" => self.set_policy(pawn_id,
                        v["which"].as_str().unwrap_or(""),
                        v["policy"].as_str().unwrap_or(""))?,
                    "allowed" => {
                        let area = if v["clear"].as_bool().unwrap_or(false) {
                            None
                        } else {
                            Some((gi("x"), gi("y"), gi("x2"), gi("y2")))
                        };
                        self.set_allowed_area(pawn_id, area)?;
                    }
                    op => return Err(format!("unknown assign op {op}")),
                }
                Ok(serde_json::json!({}))
            }
            "crop" => {
                let (x, y) = (gi("x"), gi("y"));
                let (x2, y2) = match (v["x2"].as_i64(), v["y2"].as_i64()) {
                    (Some(a), Some(b)) => (a as i32, b as i32),
                    _ => (x, y),
                };
                let n = self.set_growing_crop(
                    v["crop"].as_str().unwrap_or(""), x, y, x2, y2)?;
                Ok(serde_json::json!({"count": n}))
            }
            t => Err(format!("unknown assign cmd {t}")),
        }
    }
    /// Set one pawn's work-group priority (Work panel): 1..=4, 0=disabled.
    pub fn set_work_priority(&mut self, pawn_id: u32, group: &str,
                             priority: u8) -> Result<(), String> {
        if !WORK_GROUPS.contains(&group) {
            return Err(format!("unknown work group {group}"));
        }
        if priority > 4 { return Err("priority must be 0..=4".into()); }
        let p = self.pawns.iter_mut().find(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        p.work_priorities.insert(group.into(), priority);
        Ok(())
    }
    /// Release whatever a pawn's current job holds (reserved stack,
    /// carried items) before a direct player order replaces it.
    fn release_job_holds(&mut self, pi: usize) {
        if let Some(j) = self.pawns[pi].job.clone() {
            if let Some(sid) = j.stack_id {
                if let Some(st) = self.items.iter_mut().find(|s| s.id == sid) {
                    st.reserved_by = None;
                }
            }
            if let Some((item, count)) = &j.carrying {
                let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
                self.spawn_item(item, *count, px, py);
            }
        }
    }
    /// Direct construction order (right-click blueprint -> 施工):
    /// the chosen pawn delivers missing material first, then builds.
    /// Bypasses work priorities (explicit player control), but the
    /// blueprint stays exclusive: another pawn already on it = error.
    pub fn order_build(&mut self, pawn_id: u32, x: i32, y: i32)
        -> Result<(), String> {
        let pi = self.pawns.iter().position(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        let bp = self.blueprints.iter()
            .find(|b| !b.done && b.x == x && b.y == y).cloned()
            .ok_or_else(|| "no pending blueprint here".to_string())?;
        if self.pawns.iter().any(|q| q.alive && q.id != pawn_id
            && q.job.as_ref().map_or(false, |j| j.blueprint_id == Some(bp.id))) {
            return Err("blueprint already claimed by another pawn".into());
        }
        if self.pawns[pi].job.as_ref()
            .map_or(false, |j| j.carrying_object.is_some()) {
            return Err("pawn is carrying furniture".into());
        }
        // relocation blueprint: pick up + reinstall
        let job = if let Some((fx, fy)) = bp.move_from {
            if self.object_at(fx, fy).is_none() {
                return Err("object to move is gone".into());
            }
            Job { action_id: "core:move_object".into(), tx: fx, ty: fy,
                work_left: 0, stack_id: None, blueprint_id: Some(bp.id),
                bill_id: None, carrying: None, carrying_object: None,
                carrying_state: None, phase: 0, work_acc: 0.0 }
        } else if bp.needs.iter()
            .all(|(k, v)| bp.delivered.get(k).copied().unwrap_or(0) >= *v) {
            Job { action_id: "core:build_blueprint".into(), tx: bp.x, ty: bp.y,
                work_left: bp.work_left, stack_id: None,
                blueprint_id: Some(bp.id), bill_id: None, carrying: None,
                carrying_object: None, carrying_state: None, phase: 0,
                work_acc: 0.0 }
        } else {
            let item = bp.needs.iter()
                .find(|(k, v)| bp.delivered.get(*k).copied().unwrap_or(0) < **v)
                .map(|(k, _)| k.clone()).unwrap();
            let stack = self.items.iter()
                .find(|st| st.item == item && st.reserved_by.is_none()
                    && st.count > 0).cloned()
                .ok_or_else(|| format!("missing material {item}"))?;
            if let Some(st) = self.items.iter_mut().find(|st| st.id == stack.id) {
                st.reserved_by = Some(pawn_id);
            }
            Job { action_id: "core:deliver".into(), tx: stack.x, ty: stack.y,
                work_left: 0, stack_id: Some(stack.id),
                blueprint_id: Some(bp.id), bill_id: None, carrying: None,
                carrying_object: None, carrying_state: None, phase: 0,
                work_acc: 0.0 }
        };
        self.release_job_holds(pi);
        self.pawns[pi].job = Some(job);
        let p = &self.pawns[pi];
        self.decisions.push(DecisionRecord {
            tick: self.tick, pawn_id,
            action_id: "core:build_blueprint".into(),
            reason_key: "decision.player".into(),
            direction_goal: p.direction.as_ref().map(|d| d.goal_key.clone()),
            hunger: p.hunger, sleep: p.sleep, mood: p.mood,
            decided_by: "player".into(), ai_summary: String::new(),
            direction_influence: false,
        });
        self.log.push(LogEntry { tick: self.tick, intent: Intent {
            pawn_id, action_id: "core:build_blueprint".into(),
            params: serde_json::json!({"x": x, "y": y}),
            source: "player".into() } });
        Ok(())
    }
    /// Cancel a pending blueprint: delivered materials are refunded in
    /// full as loose items on the cell; any pawn working on it stops
    /// (carried material is dropped, never destroyed).
    pub fn cancel_blueprint(&mut self, blueprint_id: u32) -> Result<(), String> {
        let bi = blueprint_id as usize;
        let bp = self.blueprints.get(bi).cloned()
            .ok_or_else(|| format!("no blueprint {blueprint_id}"))?;
        if bp.done { return Err("blueprint already done".into()); }
        for pi in 0..self.pawns.len() {
            let on_it = self.pawns[pi].job.as_ref()
                .map_or(false, |j| j.blueprint_id == Some(blueprint_id));
            if on_it {
                if self.pawns[pi].job.as_ref()
                    .map_or(false, |j| j.carrying_object.is_some()) {
                    // furniture already picked up: reinstall on the spot
                    let j = self.pawns[pi].job.clone().unwrap();
                    let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
                    if self.object_at(px, py).is_none() {
                        if let Some(kind) = j.carrying_object.as_deref()
                            .and_then(structure_kind) {
                            self.set_object(px, py, Some(kind));
                            if let Some(state) = j.carrying_state {
                                self.object_state.insert(
                                    format!("{px},{py}"), state);
                            }
                            if kind == ObjKind::Terminal {
                                self.terminals.push((px, py));
                                self.has_terminal = true;
                            }
                        }
                    }
                    self.pawns[pi].job = None;
                } else {
                    self.release_job_holds(pi);
                    self.pawns[pi].job = None;
                }
            }
        }
        for (item, count) in &bp.delivered {
            self.spawn_item(item, *count, bp.x, bp.y);
        }
        self.blueprints[bi].delivered.clear();
        self.blueprints[bi].done = true;
        self.blueprints[bi].cancelled = true;
        self.emit("blueprint_cancelled", None,
                  &[("structure", bp.structure.clone())]);
        Ok(())
    }
    /// Cancel every pending blueprint of a prefab group (refund each).
    pub fn cancel_blueprint_group(&mut self, group_id: u32)
        -> Result<usize, String> {
        let ids: Vec<u32> = self.blueprints.iter()
            .filter(|b| !b.done && b.group_id == Some(group_id))
            .map(|b| b.id).collect();
        if ids.is_empty() {
            return Err(format!("no pending blueprints in group {group_id}"));
        }
        let n = ids.len();
        for id in ids { self.cancel_blueprint(id)?; }
        Ok(n)
    }
    /// Cancel every pending blueprint touching a rectangle (cell in
    /// rect, or a relocation whose source is in rect). Refunds each.
    pub fn cancel_blueprints_rect(&mut self, x1: i32, y1: i32,
                                  x2: i32, y2: i32) -> usize {
        let (xa, xb) = (x1.min(x2), x1.max(x2));
        let (ya, yb) = (y1.min(y2), y1.max(y2));
        let inside = |x: i32, y: i32| x >= xa && x <= xb && y >= ya && y <= yb;
        let ids: Vec<u32> = self.blueprints.iter()
            .filter(|b| !b.done && (inside(b.x, b.y)
                || b.move_from.map_or(false, |(fx, fy)| inside(fx, fy))))
            .map(|b| b.id).collect();
        let n = ids.len();
        for id in ids { let _ = self.cancel_blueprint(id); }
        n
    }
    /// Designate every non-tree object in a rectangle for demolition
    /// (Architect erase tool). Idle construction workers pick the
    /// orders up, one pawn per object. Returns new designations.
    pub fn order_demolish_rect(&mut self, x1: i32, y1: i32,
                               x2: i32, y2: i32) -> usize {
        let (xa, xb) = (x1.min(x2).max(0), x1.max(x2).min(self.w - 1));
        let (ya, yb) = (y1.min(y2).max(0), y1.max(y2).min(self.h - 1));
        let mut n = 0;
        for y in ya..=yb { for x in xa..=xb {
            if matches!(self.object_at(x, y),
                Some(k) if k != ObjKind::Tree && k != ObjKind::BerryBush)
                && !self.demolish_orders.contains(&(x, y)) {
                self.demolish_orders.push((x, y)); n += 1;
            }
        }}
        n
    }
    /// Cancel a demolish designation (and stop a pawn already on it).
    pub fn cancel_demolish(&mut self, x: i32, y: i32) -> Result<(), String> {
        let before = self.demolish_orders.len();
        self.demolish_orders.retain(|&c| c != (x, y));
        let mut stopped = false;
        for pi in 0..self.pawns.len() {
            if self.pawns[pi].job.as_ref().map_or(false, |j|
                j.action_id == "core:demolish" && j.tx == x && j.ty == y) {
                self.pawns[pi].job = None; stopped = true;
            }
        }
        if self.demolish_orders.len() == before && !stopped {
            return Err(format!("no demolish order at {x},{y}"));
        }
        Ok(())
    }

    // ---------- designations + prioritize + shift queue (RW controls) ----------
    fn designation_target_ok(&self, kind: &str, x: i32, y: i32) -> bool {
        if !self.in_bounds(x, y) { return false; }
        match kind {
            "chop" => self.object_at(x, y) == Some(ObjKind::Tree),
            "gather" => self.object_at(x, y) == Some(ObjKind::BerryBush)
                && self.object_state_at(x, y)
                    .map_or(false, |st| st.quantity > 0),
            "mine" => self.resources.iter().any(|r| r.quantity > 0
                && r.x.floor() as i32 == x && r.y.floor() as i32 == y),
            "sow" => self.zone_at(x, y) == Some(ZoneKind::Growing)
                && self.crop_at(x, y).is_none(),
            "harvest" => self.crop_at(x, y)
                .map_or(false, |c| c.growth >= 1.0),
            "haul" => self.items.iter().any(|st| st.x == x && st.y == y
                && st.count > 0
                && self.zone_at(x, y) != Some(ZoneKind::Stockpile)),
            "demolish" => matches!(self.object_at(x, y),
                Some(k) if k != ObjKind::Tree && k != ObjKind::BerryBush),
            "build" => self.blueprints.iter()
                .any(|b| !b.done && b.x == x && b.y == y),
            "fetch_water" => self.is_water_source(x, y),
            _ => false,
        }
    }
    /// Publish work to the whole colony (RW Orders). Returns the
    /// designation id (0 for demolish/build, stored elsewhere).
    pub fn designate(&mut self, kind: &str, x: i32, y: i32)
        -> Result<u32, String> {
        if !matches!(kind, "chop" | "gather" | "mine" | "sow" | "harvest" | "haul"
                     | "demolish" | "build" | "fetch_water") {
            return Err(format!("unknown designation {kind}"));
        }
        if !self.designation_target_ok(kind, x, y) {
            return Err(format!("nothing to {kind} at {x},{y}"));
        }
        match kind {
            "demolish" => {
                if !self.demolish_orders.contains(&(x, y)) {
                    self.demolish_orders.push((x, y));
                }
                Ok(0)
            }
            "build" => Ok(0), // the blueprint itself is the designation
            _ => {
                if let Some(d) = self.designations.iter()
                    .find(|d| d.kind == kind && d.x == x && d.y == y) {
                    return Ok(d.id);
                }
                let stack_id = if kind == "haul" {
                    self.items.iter()
                        .find(|st| st.x == x && st.y == y && st.count > 0)
                        .map(|st| st.id)
                } else { None };
                let id = self.next_designation_id;
                self.next_designation_id += 1;
                self.designations.push(Designation {
                    id, kind: kind.into(), x, y, stack_id });
                self.emit("designation_added", None,
                          &[("designation", kind.into())]);
                Ok(id)
            }
        }
    }
    /// Box-select designation (RW Orders drag). Returns cells added.
    pub fn designate_rect(&mut self, kind: &str, x1: i32, y1: i32,
                          x2: i32, y2: i32) -> usize {
        let (xa, xb) = (x1.min(x2).max(0), x1.max(x2).min(self.w - 1));
        let (ya, yb) = (y1.min(y2).max(0), y1.max(y2).min(self.h - 1));
        let before = self.designations.len() + self.demolish_orders.len();
        for y in ya..=yb { for x in xa..=xb {
            let _ = self.designate(kind, x, y);
        }}
        self.designations.len() + self.demolish_orders.len() - before
    }
    /// Cancel designation(s) at a cell (RW Cancel tool). kind None =
    /// every designation kind on the cell. Returns count removed.
    pub fn cancel_designation(&mut self, kind: Option<&str>,
                              x: i32, y: i32) -> usize {
        let mut n = 0;
        let before = self.designations.len();
        self.designations.retain(|d| !(d.x == x && d.y == y
            && kind.map_or(true, |k| d.kind == k)));
        n += before - self.designations.len();
        if kind.map_or(true, |k| k == "demolish") {
            if self.cancel_demolish(x, y).is_ok() { n += 1; }
        }
        if kind == Some("build") {
            if let Some(id) = self.blueprints.iter()
                .find(|b| !b.done && b.x == x && b.y == y).map(|b| b.id) {
                if self.cancel_blueprint(id).is_ok() { n += 1; }
            }
        }
        n
    }
    pub fn cancel_designations_rect(&mut self, x1: i32, y1: i32,
                                    x2: i32, y2: i32) -> usize {
        let (xa, xb) = (x1.min(x2), x1.max(x2));
        let (ya, yb) = (y1.min(y2), y1.max(y2));
        let mut n = 0;
        for y in ya..=yb { for x in xa..=xb {
            n += self.cancel_designation(None, x, y);
        }}
        n
    }
    fn designation_job(&mut self, pi: usize, d: &Designation)
        -> Option<Job> {
        let pid = self.pawns[pi].id;
        let work = |action: &str| self.registry.get(action)
            .map(|def| def.work_ticks).unwrap_or(25);
        let base = |action: &str, tx: i32, ty: i32, work_left: u32| Job {
            action_id: action.into(), tx, ty, work_left,
            stack_id: None, blueprint_id: None, bill_id: None,
            carrying: None, carrying_object: None, carrying_state: None,
            phase: 0, work_acc: 0.0 };
        match d.kind.as_str() {
            "chop" => Some(base("core:chop", d.x, d.y, work("core:chop"))),
            "gather" => Some(base("core:gather", d.x, d.y,
                                  work("core:gather"))),
            "mine" => Some(base("core:mine", d.x, d.y, work("core:mine"))),
            "fetch_water" => Some(base("core:fetch_water", d.x, d.y,
                self.params.water.fetch_work)),
            "sow" => Some(base("core:sow", d.x, d.y,
                self.params.agriculture.sow_work)),
            "harvest" => Some(base("core:harvest", d.x, d.y,
                self.params.agriculture.harvest_work)),
            "haul" => {
                let stack = self.items.iter()
                    .find(|st| Some(st.id) == d.stack_id
                        || (st.x == d.x && st.y == d.y))
                    .filter(|st| st.count > 0
                        && st.reserved_by.map_or(true, |r| r == pid))
                    .cloned()?;
                if let Some(st) = self.items.iter_mut()
                    .find(|st| st.id == stack.id) {
                    st.reserved_by = Some(pid);
                }
                let mut j = base("core:haul", stack.x, stack.y, 0);
                j.stack_id = Some(stack.id);
                Some(j)
            }
            _ => None,
        }
    }
    fn record_decision(&mut self, pawn_id: u32, action_id: &str,
                       decided_by: &str) {
        let Some(p) = self.pawns.iter().find(|p| p.id == pawn_id) else {
            return };
        self.decisions.push(DecisionRecord {
            tick: self.tick, pawn_id, action_id: action_id.into(),
            reason_key: format!("decision.{decided_by}"),
            direction_goal: p.direction.as_ref()
                .map(|d| d.goal_key.clone()),
            hunger: p.hunger, sleep: p.sleep, mood: p.mood,
            decided_by: decided_by.into(), ai_summary: String::new(),
            direction_influence: decided_by == "l2_direction",
        });
    }
    /// Idle pawns pick up published designations. Worker choice is by
    /// Work-panel priority for the designation's group (then skill,
    /// then id) -- the player does not assign a person (RW logic).
    fn assign_designations(&mut self) {
        // stale designations (tree felled, node depleted, item gone)
        let valid: Vec<bool> = self.designations.iter()
            .map(|d| self.designation_target_ok(&d.kind, d.x, d.y))
            .collect();
        let mut vi = valid.iter();
        self.designations.retain(|_| *vi.next().unwrap());
        for di in 0..self.designations.len() {
            let d = self.designations[di].clone();
            if self.target_claimed(d.x, d.y, u32::MAX) { continue; }
            let group = match d.kind.as_str() {
                "haul" => "hauling",
                _ => "gathering",
            };
            let Some(pi) = self.idle_worker_for_target(Some(group), Some((d.x, d.y)), None) else {
                continue };
            if let Some(job) = self.designation_job(pi, &d) {
                let action = job.action_id.clone();
                let pid = self.pawns[pi].id;
                self.pawns[pi].job = Some(job);
                self.record_decision(pid, &action, "designation");
            }
        }
    }
    /// Interrupt a pawn's current job for a direct player order
    /// (refunds/releases via cancel_pawn_job; queued orders kept).
    fn interrupt_pawn(&mut self, pawn_id: u32) -> Result<(), String> {
        let pi = self.pawns.iter()
            .position(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        if self.pawns[pi].job.as_ref()
            .map_or(false, |j| j.carrying_object.is_some()) {
            return Err("pawn is carrying furniture".into());
        }
        if self.pawns[pi].job.is_some() {
            let queue = std::mem::take(&mut self.pawns[pi].job_queue);
            let r = self.cancel_pawn_job(pawn_id);
            if let Some(p) = self.pawns.iter_mut()
                .find(|p| p.id == pawn_id) {
                p.job_queue = queue;
            }
            r?;
        }
        Ok(())
    }
    /// RW prioritize: player selected a pawn, then right-clicked a
    /// target. The work is designated for the colony AND this pawn is
    /// ordered to do it now, bypassing Work priorities.
    pub fn prioritize(&mut self, pawn_id: u32, kind: &str,
                      x: i32, y: i32) -> Result<(), String> {
        match kind {
            "goto" => { self.interrupt_pawn(pawn_id)?;
                        self.order_goto(pawn_id, x, y) }
            "build" => { self.interrupt_pawn(pawn_id)?;
                         self.order_build(pawn_id, x, y) }
            "demolish" => {
                self.designate("demolish", x, y)?;
                self.interrupt_pawn(pawn_id)?;
                // interrupt may have withdrawn the designation if the
                // pawn was already demolishing this cell: re-add
                let _ = self.designate("demolish", x, y);
                self.submit_intent(Intent { pawn_id,
                    action_id: "core:demolish".into(),
                    params: serde_json::json!({"x": x, "y": y}),
                    source: "player".into() })
            }
            "chop" | "gather" | "mine" | "sow" | "harvest" | "haul"
            | "fetch_water" => {
                self.designate(kind, x, y)?;
                let d = self.designations.iter()
                    .find(|d| d.kind == kind && d.x == x && d.y == y)
                    .cloned().unwrap();
                if self.target_claimed(x, y, pawn_id) {
                    return Err(
                        "target already claimed by another pawn".into());
                }
                self.interrupt_pawn(pawn_id)?;
                let pi = self.pawns.iter()
                    .position(|p| p.id == pawn_id).unwrap();
                let job = self.designation_job(pi, &d)
                    .ok_or_else(|| "target no longer available"
                        .to_string())?;
                let action = job.action_id.clone();
                self.pawns[pi].job = Some(job);
                self.record_decision(pawn_id, &action, "player");
                self.log.push(LogEntry { tick: self.tick, intent: Intent {
                    pawn_id, action_id: action,
                    params: serde_json::json!({"x": x, "y": y,
                        "prioritize": kind}),
                    source: "player".into() } });
                Ok(())
            }
            _ => Err(format!("unknown prioritize kind {kind}")),
        }
    }
    /// Prioritize a station action (sleep/research/production action)
    /// at an exact cell for the selected pawn.
    pub fn prioritize_action(&mut self, pawn_id: u32, action_id: &str,
                             x: i32, y: i32) -> Result<(), String> {
        self.interrupt_pawn(pawn_id)?;
        self.submit_intent(Intent { pawn_id,
            action_id: action_id.into(),
            params: serde_json::json!({"x": x, "y": y}),
            source: "player".into() })
    }
    /// Shift+order: queue behind the current job (RW). With no current
    /// job and an empty queue the order executes immediately.
    pub fn queue_order(&mut self, pawn_id: u32, order: QueuedOrder)
        -> Result<usize, String> {
        let pi = self.pawns.iter()
            .position(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        if self.pawns[pi].job.is_none()
            && self.pawns[pi].job_queue.is_empty() {
            self.execute_order(pawn_id, &order)?;
            return Ok(0);
        }
        self.pawns[pi].job_queue.push(order);
        Ok(self.pawns[pi].job_queue.len())
    }
    fn execute_order(&mut self, pawn_id: u32, order: &QueuedOrder)
        -> Result<(), String> {
        match order.kind.as_str() {
            "goto" => self.prioritize(pawn_id, "goto", order.x, order.y),
            "prioritize" => self.prioritize(pawn_id, &order.action_id,
                                            order.x, order.y),
            "intent" => self.prioritize_action(pawn_id, &order.action_id,
                                               order.x, order.y),
            k => Err(format!("unknown queued order {k}")),
        }
    }
    /// Shared JSON command for designation / prioritize / queue
    /// (HTTP endpoints + WASM cmd both delegate here).
    pub fn apply_designation_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let kind = v["kind"].as_str().unwrap_or("");
        let (x, y) = (v["x"].as_i64().unwrap_or(0) as i32,
                      v["y"].as_i64().unwrap_or(0) as i32);
        let rect = match (v["x2"].as_i64(), v["y2"].as_i64()) {
            (Some(x2), Some(y2)) => Some((x2 as i32, y2 as i32)),
            _ => None,
        };
        match v["type"].as_str().unwrap_or("") {
            "designate" => {
                let n = match rect {
                    Some((x2, y2)) =>
                        self.designate_rect(kind, x, y, x2, y2),
                    None => { self.designate(kind, x, y)?; 1 }
                };
                Ok(serde_json::json!({"count": n}))
            }
            "cancel_designation" => {
                let n = match rect {
                    Some((x2, y2)) =>
                        self.cancel_designations_rect(x, y, x2, y2),
                    None => self.cancel_designation(
                        if kind.is_empty() { None } else { Some(kind) },
                        x, y),
                };
                Ok(serde_json::json!({"count": n}))
            }
            "prioritize" | "queue" => {
                let pawn_id = v["pawn_id"].as_u64().unwrap_or(0) as u32;
                let action = v["action_id"].as_str().unwrap_or("");
                let queued = v["type"].as_str() == Some("queue")
                    || v["queue"].as_bool().unwrap_or(false);
                if queued {
                    let order = if !action.is_empty() {
                        QueuedOrder { kind: "intent".into(),
                            action_id: action.into(), x, y }
                    } else if kind == "goto" {
                        QueuedOrder { kind: "goto".into(),
                            action_id: String::new(), x, y }
                    } else {
                        QueuedOrder { kind: "prioritize".into(),
                            action_id: kind.into(), x, y }
                    };
                    let n = self.queue_order(pawn_id, order)?;
                    Ok(serde_json::json!({"queued": n}))
                } else if !action.is_empty() {
                    self.prioritize_action(pawn_id, action, x, y)?;
                    Ok(serde_json::json!({}))
                } else {
                    self.prioritize(pawn_id, kind, x, y)?;
                    Ok(serde_json::json!({}))
                }
            }
            t => Err(format!("unknown designation cmd {t}")),
        }
    }
    fn dispatch_queued_orders(&mut self) {
        for pi in 0..self.pawns.len() {
            while self.pawns[pi].alive && self.pawns[pi].job.is_none()
                && !self.pawns[pi].job_queue.is_empty() {
                let order = self.pawns[pi].job_queue.remove(0);
                let pid = self.pawns[pi].id;
                if self.execute_order(pid, &order).is_err() {
                    continue; // stale order: drop, try the next
                }
            }
        }
    }

    /// Architect erase tool, one box-select: erase zone cells, cancel
    /// pending blueprints (refunded), designate objects for demolition.
    pub fn erase_rect(&mut self, x1: i32, y1: i32, x2: i32, y2: i32)
        -> serde_json::Value {
        let blueprints = self.cancel_blueprints_rect(x1, y1, x2, y2);
        let zones = self.delete_zone_rect(x1, y1, x2, y2);
        let demolish = self.order_demolish_rect(x1, y1, x2, y2);
        serde_json::json!({ "zones_deleted": zones,
            "blueprints_cancelled": blueprints,
            "demolish_ordered": demolish })
    }
    /// Cancel a pending furniture relocation by source or destination
    /// cell. Furniture already picked up is reinstalled on the spot.
    pub fn cancel_move_object(&mut self, x: i32, y: i32)
        -> Result<(), String> {
        let id = self.blueprints.iter()
            .find(|b| !b.done && b.move_from.is_some()
                && (b.move_from == Some((x, y)) || (b.x, b.y) == (x, y)))
            .map(|b| b.id)
            .ok_or_else(|| format!("no pending move at {x},{y}"))?;
        self.cancel_blueprint(id)
    }
    /// Cancel a pawn's current job/order. Nothing is destroyed:
    /// reserved stacks are released, carried items drop at the pawn,
    /// consumed inputs (eat/wash/bill ingredients) are refunded as
    /// ground items, relocated furniture is reinstalled on the spot
    /// (and its move blueprint cancelled). Blueprints/bills themselves
    /// stay queued -- cancel those separately. A demolish designation
    /// the pawn was executing is also withdrawn.
    pub fn cancel_pawn_job(&mut self, pawn_id: u32) -> Result<String, String> {
        let pi = self.pawns.iter().position(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        // explicit cancel also drops Shift-queued orders (RW);
        // interrupt_pawn preserves the queue around this call
        let had_queue = !self.pawns[pi].job_queue.is_empty();
        self.pawns[pi].job_queue.clear();
        let job = match self.pawns[pi].job.clone() {
            Some(j) => j,
            None if had_queue => return Ok("queued_orders".into()),
            None => return Err(
                format!("pawn {pawn_id} has no job to cancel")),
        };
        if job.action_id == "core:move_object" {
            if let Some(bid) = job.blueprint_id {
                self.cancel_blueprint(bid)?;
                self.emit("order_cancelled", Some(pawn_id),
                          &[("action", job.action_id.clone())]);
                return Ok(job.action_id);
            }
        }
        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
        if job.action_id == "core:bill" {
            if let Some(bill) = job.bill_id.and_then(|id|
                self.bills.iter().find(|b| b.id == id).cloned()) {
                if let Some(recipe) = recipe_def(&bill.recipe_id) {
                    for (k, v) in &recipe.consumes {
                        self.spawn_item(k, *v, px, py);
                    }
                }
            }
        } else if job.action_id != "core:eat" {
            if let Some(def) = self.registry.get(&job.action_id).cloned() {
                // inputs were deducted when the intent was accepted
                // (eat's item rides in job.carrying and is refunded by
                // release_job_holds below, so it is excluded here)
                for (k, v) in &def.consumes { self.spawn_item(k, *v, px, py); }
            }
        }
        if job.action_id == "core:demolish" {
            self.demolish_orders.retain(|&c| c != (job.tx, job.ty));
        }
        self.release_job_holds(pi);
        self.pawns[pi].job = None;
        self.emit("order_cancelled", Some(pawn_id),
                  &[("action", job.action_id.clone())]);
        Ok(job.action_id)
    }
    /// Clear a pawn's L3/player direction; L2 falls back to needs.
    pub fn clear_direction(&mut self, pawn_id: u32) -> Result<(), String> {
        let p = self.pawns.iter_mut().find(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        if p.direction.take().is_none() {
            return Err(format!("pawn {pawn_id} has no direction"));
        }
        self.emit("direction_cleared", Some(pawn_id), &[]);
        Ok(())
    }
    /// Place a whole prefab (e.g. cabin2) as one blueprint group.
    /// Atomic: every cell is validated first; on any conflict nothing
    /// is placed. Trees inside the footprint are clearable (construction
    /// fells them). Cells already satisfied (existing floor/stockpile)
    /// are skipped and not charged. Returns the group id.
    pub fn place_prefab(&mut self, prefab: &str, x: i32, y: i32,
                        rotation: u32) -> Result<u32, String> {
        let def = prefab_def(prefab).ok_or_else(|| format!("unknown prefab {prefab}"))?;
        let mut plan: Vec<(i32, i32, &'static str)> = vec![];
        for (dx, dy, st) in &def.cells {
            let (rx, ry, _, _) = rotate_cell(*dx, *dy, def.w, def.h, rotation);
            let (cx, cy) = (x + rx, y + ry);
            if self.blueprint_cell_free(st, cx, cy, true)? {
                plan.push((cx, cy, st));
            }
        }
        let group_id = self.blueprints.iter()
            .filter_map(|b| b.group_id).max().map(|g| g + 1).unwrap_or(0);
        for (cx, cy, st) in &plan {
            self.push_blueprint(st, *cx, *cy, Some(group_id), Some(prefab.into()));
        }
        self.emit("prefab_placed", None, &[("prefab", prefab.into()),
            ("cells", plan.len().to_string())]);
        Ok(group_id)
    }
    /// Aggregate material/progress per prefab group for the UI.
    /// Missing construction materials, for map icons / alert bar:
    /// [{item, missing, demand, stock, label}] label = prefab or structure.
    pub fn material_alerts(&self) -> serde_json::Value {
        let mut out = vec![];
        let mut items: Vec<String> = vec![];
        for b in self.blueprints.iter().filter(|b| !b.done && b.move_from.is_none()) {
            for k in b.needs.keys() { if !items.contains(k) { items.push(k.clone()); } }
        }
        for item in items {
            let demand = self.blueprint_demand(&item);
            let stock = self.stock_of(&item);
            if demand > stock {
                let label = self.blueprints.iter()
                    .find(|b| !b.done && b.needs.contains_key(&item))
                    .map(|b| b.prefab.clone().unwrap_or_else(|| b.structure.clone()))
                    .unwrap_or_default();
                out.push(serde_json::json!({"kind": "blueprint",
                    "item": item, "missing": demand - stock,
                    "demand": demand, "stock": stock, "label": label}));
            }
        }
        // Production blockages are material alerts too (Hu
        // 2026-12-29: 訂單缺生水阻塞，右上警示欄卻完全沒警告).
        // Every non-suspended bill that cannot start -- missing
        // input, missing tool, missing station -- surfaces here;
        // suspended / stock-reached are player choices, no alert.
        for b in &self.bills {
            let Some(blocked) = self.bill_blocked(b) else { continue };
            let Some(recipe) = recipe_def(&b.recipe_id) else { continue };
            if let Some(item) = blocked.strip_prefix("missing_input:") {
                let per = recipe.consumes.iter()
                    .find(|(k, _)| *k == item).map(|(_, v)| *v)
                    .unwrap_or(1);
                let batches = match b.mode.as_str() {
                    "count" => b.remaining.max(1),
                    "until" => {
                        let (out_item, out_per) = recipe.produces
                            .first().cloned().unwrap_or(("", 1));
                        let short = (b.amount
                            - self.stock_of(out_item)).max(1);
                        (short + out_per.max(1) - 1) / out_per.max(1)
                    }
                    _ => 1,
                };
                let demand = per * batches;
                let stock = self.stock_of(item);
                out.push(serde_json::json!({"kind": "bill",
                    "item": item, "missing": (demand - stock).max(1),
                    "demand": demand, "stock": stock,
                    "label": b.recipe_id, "blocked": blocked,
                    "auto": b.auto}));
            } else if let Some(tool) =
                blocked.strip_prefix("missing_tool:") {
                out.push(serde_json::json!({"kind": "bill_tool",
                    "item": tool, "missing": 1, "demand": 1,
                    "stock": self.stock_of(tool),
                    "label": b.recipe_id, "blocked": blocked,
                    "auto": b.auto}));
            } else if let Some(station) = blocked.strip_prefix("no_") {
                out.push(serde_json::json!({"kind": "bill_station",
                    "item": station, "missing": 1, "demand": 1,
                    "stock": 0, "label": b.recipe_id,
                    "blocked": blocked, "auto": b.auto}));
            }
        }
        serde_json::Value::Array(out)
    }
    pub fn blueprint_groups(&self) -> serde_json::Value {
        let mut groups: BTreeMap<u32, serde_json::Value> = BTreeMap::new();
        for b in &self.blueprints {
            let Some(g) = b.group_id else { continue };
            let e = groups.entry(g).or_insert_with(|| serde_json::json!({
                "group_id": g, "prefab": b.prefab, "cells": 0, "done_cells": 0,
                "needs": {}, "delivered": {}, "x": b.x, "y": b.y }));
            e["cells"] = serde_json::json!(e["cells"].as_i64().unwrap() + 1);
            if b.done { e["done_cells"] =
                serde_json::json!(e["done_cells"].as_i64().unwrap() + 1); }
            for (k, v) in &b.needs {
                let cur = e["needs"][k].as_i64().unwrap_or(0);
                e["needs"][k] = serde_json::json!(cur + v);
            }
            for (k, v) in &b.delivered {
                let cur = e["delivered"][k].as_i64().unwrap_or(0);
                e["delivered"][k] = serde_json::json!(cur + v);
            }
        }
        serde_json::Value::Array(groups.into_values().collect())
    }
    /// Room detection (simple): flood-fill areas enclosed by walls/doors.
    /// A region that does not touch the map edge is a room; its label
    /// comes from the furniture inside (2 beds + living gear = cabin).
    pub fn rooms(&self) -> serde_json::Value {
        let mut seen = vec![false; (self.w * self.h) as usize];
        let mut out = vec![];
        let enclosed = |x: i32, y: i32| matches!(self.object_at(x, y),
            Some(ObjKind::Wall) | Some(ObjKind::Door));
        for sy in 0..self.h { for sx in 0..self.w {
            if seen[self.idx(sx, sy)] || enclosed(sx, sy) { continue; }
            let mut stack = vec![(sx, sy)];
            seen[self.idx(sx, sy)] = true;
            let mut cells = vec![];
            let mut touches_edge = false;
            while let Some((x, y)) = stack.pop() {
                cells.push((x, y));
                if x == 0 || y == 0 || x == self.w - 1 || y == self.h - 1 {
                    touches_edge = true;
                }
                for (dx, dy) in [(1,0),(-1,0),(0,1),(0,-1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if self.in_bounds(nx, ny) && !seen[self.idx(nx, ny)]
                        && !enclosed(nx, ny) {
                        seen[self.idx(nx, ny)] = true;
                        stack.push((nx, ny));
                    }
                }
            }
            if touches_edge || cells.is_empty() { continue; }
            let count = |k: ObjKind| cells.iter()
                .filter(|&&(x, y)| self.object_at(x, y) == Some(k)).count();
            let beds = count(ObjKind::Bed);
            let label = if beds >= 2 && count(ObjKind::Table) >= 1 { "room.cabin" }
                else if beds >= 1 { "room.bedroom" }
                else if count(ObjKind::Workbench) + count(ObjKind::CraftingBench)
                    + count(ObjKind::Stove) + count(ObjKind::ResearchBench) >= 1 {
                    "room.workshop" }
                else { "room.room" };
            let cx = cells.iter().map(|c| c.0).sum::<i32>() as f32 / cells.len() as f32;
            let cy = cells.iter().map(|c| c.1).sum::<i32>() as f32 / cells.len() as f32;
            out.push(serde_json::json!({
                "label_key": label, "cells": cells.len(), "beds": beds,
                "cx": cx, "cy": cy,
                "x": cells.iter().map(|c| c.0).min().unwrap(),
                "y": cells.iter().map(|c| c.1).min().unwrap(),
                "w": cells.iter().map(|c| c.0).max().unwrap()
                    - cells.iter().map(|c| c.0).min().unwrap() + 1,
                "h": cells.iter().map(|c| c.1).max().unwrap()
                    - cells.iter().map(|c| c.1).min().unwrap() + 1,
            }));
        }}
        serde_json::Value::Array(out)
    }
    fn loose_stack(&self) -> Option<&ItemStack> {
        // tools stay at the stockpile; never haul the tool kit around
        self.items.iter().find(|s| s.reserved_by.is_none()
            && self.zone_at(s.x, s.y) != Some(ZoneKind::Stockpile) && s.count > 0)
    }
}

// ---------- production queue (bills) ----------
// Station bills: player orders (make N / until stock X / forever),
// executed in queue order by one pawn per station. Each recipe has a
// home station (stove / crafting bench); the generic workbench is a
// fallback. Recipes need a
// tool (saw/pot/wrench) present in stock; the tool is equipment and is
// not consumed. Missing tool or input = bill blocked, pawn does other
// work instead of queueing on the bench.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bill {
    pub id: u32,
    pub recipe_id: String,
    pub mode: String, // "count" | "until" | "forever"
    pub amount: i64,
    #[serde(default)] pub remaining: i64,
    #[serde(default)] pub done_count: i64,
    #[serde(default)] pub suspended: bool,
    /// auto-created from blueprint material demand (not player-ordered)
    #[serde(default)] pub auto: bool,
}
#[derive(Clone, Debug)]
pub struct Recipe {
    pub id: &'static str,
    /// home station: "stove" | "crafting_bench" (workbench = fallback)
    pub station: &'static str,
    pub work_ticks: u32,
    pub tool: Option<&'static str>,
    pub consumes: Vec<(&'static str, i64)>,
    pub produces: Vec<(&'static str, i64)>,
}
pub fn recipe_def(id: &str) -> Option<Recipe> {
    let r = |id, station, work_ticks, tool, consumes, produces| Recipe {
        id, station, work_ticks, tool, consumes, produces };
    Some(match id {
        // cabin material chain: wood --saw--> planks (crafting bench)
        "make_plank" => r("make_plank", "crafting_bench", 60, Some("saw"), vec![("wood", 1)], vec![("plank", 3)]),
        "purify_water" => r("purify_water", "stove", 50, Some("pot"), vec![("raw_water", 2)], vec![("clean_water", 2)]),
        "preserve_food" => r("preserve_food", "stove", 70, Some("pot"), vec![("food", 2)], vec![("preserved_food", 1)]),
        "repair_machine" => r("repair_machine", "crafting_bench", 80, Some("wrench"), vec![("parts", 1)], vec![]),
        "make_saw" => r("make_saw", "crafting_bench", 90, None, vec![("wood", 1), ("parts", 2)], vec![("saw", 1)]),
        "make_pot" => r("make_pot", "crafting_bench", 90, None, vec![("parts", 2)], vec![("pot", 1)]),
        // wall material chain: mine stone -> cut blocks; mine iron -> smelt steel
        "cut_stone_block" => r("cut_stone_block", "crafting_bench", 60, None, vec![("stone", 1)], vec![("stone_block", 1)]),
        "smelt_steel" => r("smelt_steel", "stove", 80, None, vec![("iron_ore", 2)], vec![("steel", 1)]),
        _ => return None,
    })
}
pub fn recipe_defs() -> serde_json::Value {
    ["make_plank", "purify_water", "preserve_food", "repair_machine",
     "make_saw", "make_pot", "cut_stone_block", "smelt_steel"].iter().filter_map(|id| recipe_def(id)).map(|r| {
        serde_json::json!({"id": r.id, "station": r.station,
            "work_ticks": r.work_ticks, "tool": r.tool,
            "consumes": r.consumes.iter().cloned().collect::<BTreeMap<_, _>>(),
            "produces": r.produces.iter().cloned().collect::<BTreeMap<_, _>>()})
    }).collect::<Vec<_>>().into()
}

impl Sim {
    pub fn add_bill(&mut self, recipe_id: &str, mode: &str, amount: i64)
        -> Result<u32, String> {
        recipe_def(recipe_id).ok_or_else(|| format!("unknown recipe {recipe_id}"))?;
        if !matches!(mode, "count" | "until" | "forever") {
            return Err(format!("unknown bill mode {mode}"));
        }
        let id = self.next_bill_id; self.next_bill_id += 1;
        self.bills.push(Bill { id, recipe_id: recipe_id.into(), mode: mode.into(),
            amount, remaining: if mode == "count" { amount.max(1) } else { 0 },
            done_count: 0, suspended: false, auto: false });
        Ok(id)
    }
    pub fn set_bill_suspended(&mut self, id: u32, suspended: bool) -> Result<(), String> {
        let b = self.bills.iter_mut().find(|b| b.id == id)
            .ok_or_else(|| format!("no bill {id}"))?;
        b.suspended = suspended; Ok(())
    }
    pub fn delete_bill(&mut self, id: u32) -> Result<(), String> {
        if !self.bills.iter().any(|b| b.id == id) {
            return Err(format!("no bill {id}"));
        }
        // stop the pawn executing it (ingredients refunded, not lost)
        let workers: Vec<u32> = self.pawns.iter()
            .filter(|p| p.job.as_ref().map_or(false, |j| j.bill_id == Some(id)))
            .map(|p| p.id).collect();
        for pid in workers { let _ = self.cancel_pawn_job(pid); }
        self.bills.retain(|b| b.id != id);
        Ok(())
    }
    /// Delete every production order (active workers stop, refunded).
    pub fn clear_bills(&mut self) -> usize {
        let ids: Vec<u32> = self.bills.iter().map(|b| b.id).collect();
        let n = ids.len();
        for id in ids { let _ = self.delete_bill(id); }
        n
    }
    pub fn move_bill(&mut self, id: u32, dir: i32) -> Result<(), String> {
        let i = self.bills.iter().position(|b| b.id == id)
            .ok_or_else(|| format!("no bill {id}"))?;
        let j = (i as i32 + dir).clamp(0, self.bills.len() as i32 - 1) as usize;
        self.bills.swap(i, j); Ok(())
    }
    /// Why a bill cannot start right now (None = ready).
    pub fn bill_blocked(&self, b: &Bill) -> Option<String> {
        if b.suspended { return Some("suspended".into()); }
        let recipe = recipe_def(&b.recipe_id)?;
        if b.mode == "count" && b.remaining <= 0 { return Some("done".into()); }
        if b.mode == "until" {
            if let Some((item, _)) = recipe.produces.first() {
                if self.stock_of(item) >= b.amount { return Some("stock_reached".into()); }
            }
        }
        if let Some(tool) = recipe.tool {
            if self.stock_of(tool) <= 0 { return Some(format!("missing_tool:{tool}")); }
        }
        for (k, v) in &recipe.consumes {
            if self.stock_of(k) < *v { return Some(format!("missing_input:{k}")); }
        }
        // home station, or generic workbench fallback (old saves)
        if !(0..self.h).any(|y| (0..self.w).any(|x|
            self.object_at(x, y)
                .map_or(false, |k| station_matches(recipe.station, k)))) {
            return Some(format!("no_{}", recipe.station));
        }
        None
    }
    /// Bill queue command from clients: {op:add|suspend|resume|delete|up|down, ...}
    pub fn apply_bill_cmd(&mut self, v: &serde_json::Value) -> Result<u32, String> {
        let id = v["id"].as_u64().unwrap_or(0) as u32;
        match v["op"].as_str().unwrap_or("add") {
            "add" => self.add_bill(v["recipe_id"].as_str().unwrap_or(""),
                v["mode"].as_str().unwrap_or("count"),
                v["amount"].as_i64().unwrap_or(1)),
            "suspend" => self.set_bill_suspended(id, true).map(|_| id),
            "resume" => self.set_bill_suspended(id, false).map(|_| id),
            "delete" => self.delete_bill(id).map(|_| id),
            "clear" => Ok(self.clear_bills() as u32),
            "up" => self.move_bill(id, -1).map(|_| id),
            "down" => self.move_bill(id, 1).map(|_| id),
            op => Err(format!("unknown bill op {op}")),
        }
    }
    /// Total undelivered material demand from pending blueprints.
    pub fn blueprint_demand(&self, item: &str) -> i64 {
        self.blueprints.iter().filter(|b| !b.done && b.move_from.is_none())
            .map(|b| (b.needs.get(item).copied().unwrap_or(0)
                - b.delivered.get(item).copied().unwrap_or(0)).max(0)).sum()
    }
    /// Material chain must not dead-end: a placed blueprint that needs
    /// planks auto-orders sawing (and chopping via utility priority),
    /// instead of waiting for a manual bill nobody placed.
    fn ensure_blueprint_material_bills(&mut self) {
        let mut items: Vec<String> = vec![];
        for b in self.blueprints.iter().filter(|b| !b.done && b.move_from.is_none()) {
            for k in b.needs.keys() { if !items.contains(k) { items.push(k.clone()); } }
        }
        for item in items {
            let missing = self.blueprint_demand(&item) - self.stock_of(&item);
            if missing <= 0 { continue; }
            let Some(recipe) = ["make_plank","purify_water","preserve_food","make_saw","make_pot","cut_stone_block","smelt_steel"]
                .iter().filter_map(|id| recipe_def(id))
                .find(|r| r.produces.iter().any(|(k, _)| *k == item)) else { continue };
            let per = recipe.produces.iter().find(|(k, _)| *k == item).unwrap().1.max(1);
            let batches = (missing + per - 1) / per;
            if let Some(b) = self.bills.iter_mut().find(|b| b.auto && b.recipe_id == recipe.id) {
                b.remaining = b.remaining.max(batches);
                b.suspended = false;
            } else if !self.bills.iter().any(|b| b.recipe_id == recipe.id && !b.suspended
                && (b.mode == "forever" || (b.mode == "count" && b.remaining >= batches)
                    || (b.mode == "until" && b.amount >= self.stock_of(&item) + missing))) {
                let id = self.next_bill_id; self.next_bill_id += 1;
                self.bills.push(Bill { id, recipe_id: recipe.id.into(), mode: "count".into(),
                    amount: batches, remaining: batches, done_count: 0,
                    suspended: false, auto: true });
            }
        }
    }
    /// Water chain must not dead-end (Hu 2026-12-29): clean water
    /// below target auto-orders purification at the stove AND
    /// dispatches fetchers to the nearest river bank / well for the
    /// raw water those batches need. A suspended purify bill is
    /// respected (player choice), a deleted auto bill is recreated
    /// while the shortage lasts (same rule as blueprint materials).
    fn ensure_water_chain(&mut self) {
        let target = self.params.production.clean_water_target;
        let clean = self.stock_of("clean_water");
        if clean >= target { return; }
        let batches = ((target - clean) + 1) / 2; // 2 raw -> 2 clean
        let covered = self.bills.iter().any(|b|
            b.recipe_id == "purify_water"
            && (b.suspended || b.mode == "forever"
                || (b.mode == "count" && b.remaining >= batches)
                || (b.mode == "until" && b.amount >= target)));
        if !covered {
            if let Some(b) = self.bills.iter_mut().find(|b|
                b.auto && b.recipe_id == "purify_water") {
                b.remaining = b.remaining.max(batches);
                b.amount = b.amount.max(batches);
            } else {
                let id = self.next_bill_id; self.next_bill_id += 1;
                self.bills.push(Bill { id,
                    recipe_id: "purify_water".into(),
                    mode: "count".into(), amount: batches,
                    remaining: batches, done_count: 0,
                    suspended: false, auto: true });
            }
        }
        // raw water still needed, minus stock, minus trips underway
        let fetching = self.pawns.iter().filter(|q| q.alive
            && q.job.as_ref().map_or(false, |j|
                j.action_id == "core:fetch_water")).count() as i64;
        let mut need = batches * 2 - self.stock_of("raw_water")
            - fetching * self.params.water.fetch_yield.max(1);
        while need > 0 {
            let Some(pi) = self.idle_worker_for(Some("gathering"))
                else { break };
            let pid = self.pawns[pi].id;
            let from = (self.pawns[pi].x, self.pawns[pi].y);
            let Some((tx, ty)) = self.find_water_source(from, pid)
                else { break };
            if !self.pawns[pi].in_allowed_area(tx, ty) { break; }
            self.pawns[pi].job = Some(Job {
                action_id: "core:fetch_water".into(), tx, ty,
                work_left: self.params.water.fetch_work,
                stack_id: None, blueprint_id: None, bill_id: None,
                carrying: None, carrying_object: None,
                carrying_state: None, phase: 0, work_acc: 0.0 });
            // attribution: if this pawn's direction chain step is
            // fetching, the dispatch IS the direction at work
            let via_direction = self.direction_chain(&self.pawns[pi])
                .map_or(false, |(step, _)| step == "core:fetch_water");
            self.record_decision(pid, "core:fetch_water",
                if via_direction { "l2_direction" } else { "l2_need" });
            need -= self.params.water.fetch_yield.max(1);
        }
    }
    fn assign_bills(&mut self) {
        // queue order; one pawn per station (generic reservation)
        for bi in 0..self.bills.len() {
            let bill = self.bills[bi].clone();
            if self.bill_blocked(&bill).is_some() { continue; }
            if self.pawns.iter().any(|q| q.alive && q.job.as_ref()
                .map_or(false, |j| j.bill_id == Some(bill.id))) { continue; }
            let Some(pi) = self.idle_worker_for(Some("production"))
                else { break };
            let pid = self.pawns[pi].id;
            let from = (self.pawns[pi].x, self.pawns[pi].y);
            let recipe = recipe_def(&bill.recipe_id).unwrap();
            let Some((tx, ty)) = self.find_station(recipe.station, from, pid, "core:bill")
                else { continue };
            if !self.pawns[pi].in_allowed_area(tx, ty) { continue; }
            for (k, v) in &recipe.consumes { self.deduct(k, *v); }
            self.pawns[pi].job = Some(Job { action_id: "core:bill".into(),
                tx, ty, work_left: recipe.work_ticks, stack_id: None,
                blueprint_id: None, bill_id: Some(bill.id),
                carrying: None, carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0 });
            let _ = bi;
        }
    }
}

// ---------- player-as-commander dialogue (Hu 2026-12-29) ----------
// The player is a distant commander talking over comms, not a god
// clicking orders: conversation can request work, extract a
// promise, or suggest a direction -- and the settler may refuse
// (needs / mood / personality / relationship with the commander).
// Core decides outcomes deterministically; L3 only words the reply
// when AI is enabled (template otherwise), and must not contradict
// the decided outcome. Comm coverage: without a terminal only
// near camp (stockpile radius, params.knowledge.camp_comm_radius);
// a terminal extends reach to its LAN radius. Outside coverage the
// message simply does not get through.
impl Sim {
    pub fn comm_coverage(&self, p: &Pawn) -> &'static str {
        if self.terminals.iter().any(|(tx, ty)|
            (p.x - tx).abs() + (p.y - ty).abs()
                <= self.params.knowledge.terminal_radius) {
            return "terminal";
        }
        let (cx, cy) = self.nearest_stockpile((p.x, p.y))
            .unwrap_or((50, 50));
        if (p.x - cx).abs() + (p.y - cy).abs()
            <= self.params.knowledge.camp_comm_radius {
            "camp"
        } else { "none" }
    }
    fn dialogue_action(&self, text: &str) -> Option<String> {
        let t = text.to_lowercase();
        let has = |keys: &[&str]| keys.iter().any(|k| t.contains(k));
        let purify = self.registry.ids().into_iter()
            .find(|id| id.contains("purify_water"));
        if has(&["取水", "fetch water", "fetch_water"]) {
            Some("core:fetch_water".into())
        } else if has(&["淨水", "飲水", "purify", "clean water"]) {
            purify.or_else(|| Some("core:fetch_water".into()))
        } else if has(&["食物", "採集", "漿果", "food", "gather",
                       "berries", "農耕", "收穫", "harvest"]) {
            Some("core:gather".into())
        } else if has(&["砍樹", "木材", "chop", "wood"]) {
            Some("core:chop".into())
        } else if has(&["建造", "蓋房", "施工", "build", "construct"]) {
            Some("core:build_wall".into())
        } else if has(&["研究", "research"]) {
            Some("core:research".into())
        } else if has(&["休息", "睡覺", "rest", "sleep"]) {
            Some("core:sleep".into())
        } else { None }
    }
    fn dialogue_goal_key(action: &str) -> &'static str {
        if action.contains("purify_water") { "direction.purify" }
        else if action == "core:fetch_water" { "direction.fetch_water" }
        else if action == "core:gather" { "direction.stockpile_food" }
        else if action == "core:chop" { "direction.chop" }
        else if action == "core:build_wall" { "direction.build" }
        else { "direction.stockpile_food" }
    }
    /// Send one commander message. Returns the decided outcome;
    /// the pawn's template reply is immediate, an AI reply (when
    /// enabled) is queued and appended when it returns.
    pub fn send_player_message(&mut self, pawn_id: u32, text: &str)
        -> Result<serde_json::Value, String> {
        let text: String = text.trim().chars().take(500).collect();
        if text.is_empty() { return Err("empty message".into()); }
        let pi = self.pawns.iter()
            .position(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        let coverage = self.comm_coverage(&self.pawns[pi]);
        if coverage == "none" {
            return Err(if self.locale.lang.starts_with("zh") {
                "通訊未覆蓋：無終端時只能聯絡營地附近的角色；蓋終端可擴大覆蓋。".into()
            } else {
                "out of comm range: without a terminal only settlers                  near camp can be reached; build a terminal to extend                  coverage.".into()
            });
        }
        let zh = self.locale.lang.starts_with("zh");
        let lower = text.to_lowercase();
        let has = |keys: &[&str]| keys.iter().any(|k| lower.contains(k));
        let action = self.dialogue_action(&text);
        let kind = if action.is_some()
            && has(&["答應", "承諾", "promise", "保證"]) {
            "promise"
        } else if action.is_some()
            && has(&["專注", "優先", "方向", "focus", "prioritize",
                     "prioritise"]) {
            "direction"
        } else if action.is_some() {
            "request"
        } else if has(&["你好", "謝謝", "辛苦", "加油", "hello",
                         "thanks", "thank you"]) {
            "friendly"
        } else if has(&["怎麼樣", "還好嗎", "狀況", "how are you",
                         "status", "報告"]) {
            "status"
        } else { "chat" };
        // acceptance: relationship + mood + personality - need strain
        let p = &self.pawns[pi];
        let (compassion, diligence, caution) = p.attr.as_ref()
            .map(|a| (a.personality.compassion as f32,
                      a.personality.diligence as f32,
                      a.personality.caution as f32))
            .unwrap_or((0.0, 0.0, 0.0));
        let mut score = 50.0 + p.player_trust * 0.3
            + p.player_affection * 0.2 + (p.mood - 50.0) * 0.3
            + compassion * 0.15 + diligence * 0.1 - caution * 0.05;
        let mut refuse_reason = "";
        if matches!(kind, "request" | "promise" | "direction") {
            if (p.hunger < self.params.thresholds.hunger_eat
                || p.sleep < self.params.thresholds.sleep_rest)
                && action.as_deref() != Some("core:sleep") {
                score -= 35.0; refuse_reason = "needs";
            }
            if p.direction.as_ref().map_or(false, |d|
                d.source == "l3"
                && d.focus_action.as_deref() != action.as_deref()) {
                score -= 12.0;
                if refuse_reason.is_empty() {
                    refuse_reason = "own_direction";
                }
            }
        }
        let accepted = !matches!(kind, "request" | "promise"
                                 | "direction") || score >= 45.0;
        let name = self.pawns[pi].name.clone();
        let act_zh = action.as_deref().map(|a|
            self.locale.tr(&format!("action.{}.desc",
                a.replace(':', "."))));
        let _ = act_zh;
        let effect: String;
        let reply: String;
        match kind {
            "request" | "direction" if accepted => {
                let a = action.clone().unwrap();
                let _ = self.set_direction(pawn_id,
                    Self::dialogue_goal_key(&a), Some(a.clone()),
                    "player");
                self.pawns[pi].player_trust =
                    (self.pawns[pi].player_trust + 3.0).min(100.0);
                self.pawns[pi].player_affection =
                    (self.pawns[pi].player_affection + 2.0).min(100.0);
                effect = format!("direction:{a}");
                reply = if zh {
                    if diligence >= 40.0 {
                        "收到，指揮官。我這就調整優先順序去辦。".into()
                    } else if compassion >= 40.0 {
                        "好，我明白這對大家重要，我去處理。".into()
                    } else { "了解，我會把這件事排到前面。".into() }
                } else {
                    "Understood, Commander. I'll make it my priority."
                        .into()
                };
            }
            "promise" if accepted => {
                let a = action.clone().unwrap();
                let id = self.player_commitments.len() as u32;
                self.player_commitments.push(PlayerCommitment {
                    id, pawn_id, action_id: a.clone(),
                    deadline_tick: self.tick
                        + self.params.daynight.ticks_per_day / 2,
                    status: CommitmentStatus::Pending });
                let _ = self.set_direction(pawn_id,
                    Self::dialogue_goal_key(&a), Some(a.clone()),
                    "player");
                self.pawns[pi].player_trust =
                    (self.pawns[pi].player_trust + 2.0).min(100.0);
                effect = format!("commitment:{a}");
                reply = if zh {
                    "我答應你，指揮官。半天之內我會做到，做不到我會親自回報。".into()
                } else {
                    "I promise, Commander. Within half a day — and                      I'll report back myself if I can't.".into()
                };
            }
            "request" | "direction" | "promise" => {
                self.pawns[pi].player_trust =
                    (self.pawns[pi].player_trust - 1.0).max(-100.0);
                effect = format!("refused:{refuse_reason}");
                reply = if zh {
                    match refuse_reason {
                        "needs" => "指揮官，我現在又餓又累，硬撐只會出事。讓我先吃點東西休息一下，之後再說，好嗎？".into(),
                        "own_direction" => "我手邊已經有在推的事了，現在改方向會前功盡棄。等我告一段落再談。".into(),
                        _ => "抱歉，指揮官，這件事我現在沒辦法答應。".into(),
                    }
                } else {
                    "Sorry, Commander, I can't take that on right now."
                        .into()
                };
            }
            "friendly" => {
                self.pawns[pi].player_affection =
                    (self.pawns[pi].player_affection + 3.0).min(100.0);
                self.pawns[pi].belonging =
                    (self.pawns[pi].belonging + 5.0).min(100.0);
                effect = "affection+3".into();
                reply = if zh {
                    if compassion >= 40.0 {
                        "謝謝你還惦記著我們。聽到你的聲音，大家都安心一點。".into()
                    } else { "收到。營地這邊還撐得住，你放心。".into() }
                } else {
                    "Thanks for checking in, Commander. We're holding on."
                        .into()
                };
            }
            "status" => {
                let p = &self.pawns[pi];
                let known = |k: &str|
                    p.known_stock.get(k).copied().unwrap_or(0);
                reply = if zh {
                    format!("報告指揮官：我心情 {}，飢餓 {}，睡眠 {}。{}",
                        p.mood as i32, p.hunger as i32, p.sleep as i32,
                        if known("clean_water")
                            < self.params.production.clean_water_target {
                            "我知道的淨水不多了，這點要留意。"
                        } else if known("food")
                            < self.params.production.food_target {
                            "我知道的食物偏少。"
                        } else { "我知道的庫存還算夠用。" })
                } else {
                    format!("Report, Commander: mood {}, hunger {},                              sleep {}.", p.mood as i32,
                            p.hunger as i32, p.sleep as i32)
                };
                effect = "status_report".into();
            }
            _ => {
                self.pawns[pi].player_affection =
                    (self.pawns[pi].player_affection + 1.0).min(100.0);
                effect = "chat".into();
                let p = &self.pawns[pi];
                reply = if zh {
                    if p.mood < 35.0 {
                        "嗯……老實說最近不太好過。不過聽到你的聲音，至少知道我們沒被忘記。".into()
                    } else if compassion >= 40.0 {
                        "我在聽。營地的事我會盯著，你那邊也保重。".into()
                    } else {
                        "收到，指揮官。有需要我做的事就直說，我會判斷能不能接。".into()
                    }
                } else {
                    "Copy that, Commander. Tell me what you need and                      I'll judge whether I can take it on.".into()
                };
            }
        }
        let push = |sim: &mut Self, role: &str, text: String,
                    source: &str, accepted: Option<bool>,
                    effect: String| {
            let id = sim.next_dialogue_id;
            sim.next_dialogue_id += 1;
            sim.player_dialogue.push(DialogueEntry {
                id, tick: sim.tick, pawn_id, role: role.into(),
                text, source: source.into(), accepted, effect });
            if sim.player_dialogue.len() > 200 {
                sim.player_dialogue
                    .drain(..sim.player_dialogue.len() - 200);
            }
        };
        push(self, "player", text.clone(), "player", None,
             String::new());
        push(self, "pawn", reply.clone(), "template",
             Some(accepted), effect.clone());
        self.record_speech(pi, None, "topic.player_dialogue",
                           reply.clone(), "template", "");
        self.emit("player_dialogue", Some(pawn_id),
                  &[("kind", kind.into()),
                    ("accepted", accepted.to_string())]);
        // AI words the reply (outcome already decided by core)
        let ai_queued = if self.ai_config.enabled {
            let id = self.next_ai_request_id;
            self.next_ai_request_id += 1;
            self.ai_requests.push(AiRequest { id, pawn_id,
                reason: "player_dialogue".into(),
                detail: format!("kind={kind} accepted={accepted}                                  effect={effect}"),
                queued_tick: self.tick, status: "queued".into(),
                kind: "player_dialogue".into(), topic: text,
                listener_id: None });
            true
        } else { false };
        Ok(serde_json::json!({"pawn_id": pawn_id, "name": name,
            "coverage": coverage, "kind": kind,
            "accepted": accepted, "effect": effect,
            "reply": reply, "ai_queued": ai_queued,
            "player_trust": self.pawns[pi].player_trust,
            "player_affection": self.pawns[pi].player_affection}))
    }
    pub fn apply_dialogue_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        self.send_player_message(
            v["pawn_id"].as_u64().unwrap_or(0) as u32,
            v["text"].as_str().unwrap_or(""))
    }
}

// ---------- L3 AI interface (OpenAI-compatible, local models) ----------
// Architecture: the deterministic core NEVER does network I/O in
// step(). It queues AiRequests on the five triggers (morning / major
// event / manual / commitment / mood breakdown); the host performs
// HTTP -- the web server worker thread via OpenAiCompatibleProvider,
// or the Pages browser via fetch (CORS applies there) -- and submits
// the raw content back through apply_ai_result(), which validates
// the intent JSON and falls back to MockL3 on any failure. Direction
// only: L3 sets goal+focus, L2 simulates daily behaviour, player
// intervention replaces direction visibly. See docs/ai-interface.md.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiConfig {
    #[serde(default)] pub enabled: bool,
    /// Base URL, e.g. http://localhost:11434/v1 (Ollama) or
    /// http://localhost:1234/v1 (LM Studio). A full
    /// .../chat/completions URL is also accepted.
    #[serde(default = "default_ai_endpoint")] pub endpoint: String,
    #[serde(default)] pub model: String,
    /// Local models usually need none. Never in snapshot/save.
    #[serde(default, skip_serializing)] pub api_key: String,
    #[serde(default = "default_ai_timeout")] pub timeout_ms: u64,
    #[serde(default = "default_ai_temperature")] pub temperature: f32,
}
fn default_ai_endpoint() -> String { "http://localhost:11434/v1".into() }
fn default_ai_timeout() -> u64 { 30_000 }
fn default_ai_temperature() -> f32 { 0.7 }
impl Default for AiConfig {
    fn default() -> Self { AiConfig { enabled: false,
        endpoint: default_ai_endpoint(), model: String::new(),
        api_key: String::new(), timeout_ms: default_ai_timeout(),
        temperature: default_ai_temperature() } }
}
impl AiConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !(self.endpoint.starts_with("http://")
            || self.endpoint.starts_with("https://")) {
            return Err("AI endpoint must start with http:// or https://".into());
        }
        if self.enabled && self.model.trim().is_empty() {
            return Err("AI model is required when enabled".into());
        }
        Ok(())
    }
    pub fn chat_url(&self) -> String {
        let e = self.endpoint.trim().trim_end_matches('/');
        if e.ends_with("/chat/completions") { e.to_string() }
        else { format!("{e}/chat/completions") }
    }
    pub fn models_url(&self) -> String {
        let e = self.endpoint.trim().trim_end_matches('/');
        if let Some(base) = e.strip_suffix("/chat/completions") {
            format!("{base}/models")
        } else { format!("{e}/models") }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiRequest {
    pub id: u32, pub pawn_id: u32,
    /// morning | major_event | manual | commitment | mood_breakdown
    /// | socialize (chat)
    pub reason: String,
    #[serde(default)] pub detail: String,
    pub queued_tick: u64,
    /// queued | inflight (host has taken it)
    #[serde(default)] pub status: String,
    /// direction | chat
    #[serde(default = "default_ai_kind")] pub kind: String,
    #[serde(default)] pub topic: String,
    #[serde(default)] pub listener_id: Option<u32>,
}
fn default_ai_kind() -> String { "direction".into() }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiAudit {
    pub tick: u64, pub pawn_id: u32, pub reason: String,
    /// ok | fallback
    pub status: String,
    pub goal: String, pub focus_action: Option<String>,
    pub rationale: String, pub raw_summary: String,
    pub model: String, pub error: String,
}
#[derive(Clone, Debug)]
pub struct L3Decision {
    pub goal: String, pub focus_action: Option<String>,
    pub rationale: String, pub raw_summary: String,
}
#[derive(Clone, Debug)]
pub struct AiPayload {
    pub request_id: u32, pub pawn_id: u32, pub reason: String,
    pub kind: String,
    pub observation: serde_json::Value,
    pub messages: Vec<serde_json::Value>,
    pub valid_actions: Vec<String>,
}

pub trait L3Provider {
    fn decide(&self, payload: &AiPayload) -> Result<L3Decision, String>;
}

/// Deterministic mock: offline play, tests, and the fallback whenever
/// the real provider times out / errors / returns invalid intent.
pub struct MockL3;
impl L3Provider for MockL3 {
    fn decide(&self, payload: &AiPayload) -> Result<L3Decision, String> {
        let stock = if payload.observation.get("known_stock").is_some() {
            &payload.observation["known_stock"]
        } else { &payload.observation["stock"] };
        let get = |k: &str| stock[k].as_i64().unwrap_or(0);
        let (goal, focus) =
            if get("clean_water") < 4 && get("raw_water") < 2 {
                ("direction.fetch_water", Some("core:fetch_water"))
            } else if get("clean_water") < 4 && get("raw_water") >= 2 {
                ("direction.purify",
                 Some("example.survival_workshop:purify_water"))
            } else if get("food") < 8 {
                ("direction.stockpile_food", Some("core:gather"))
            } else if get("wood") < 8 {
                ("direction.chop", Some("core:chop"))
            } else {
                ("direction.stockpile_food", Some("core:gather"))
            };
        Ok(L3Decision { goal: goal.into(),
            focus_action: focus.map(|f| f.to_string()),
            rationale: "mock direction (offline/fallback)".into(),
            raw_summary: String::new() })
    }
}

/// OpenAI-compatible chat-completions provider over std TcpStream.
/// No new dependency: local models (Ollama/LM Studio/llama.cpp) are
/// plain HTTP on localhost. HTTPS endpoints are rejected with a
/// clear error (no TLS stack in core); use a local model or a
/// local reverse proxy. See docs/ai-interface.md.
pub struct OpenAiCompatibleProvider { pub config: AiConfig }
impl OpenAiCompatibleProvider {
    pub fn new(config: AiConfig) -> Self { Self { config } }
    /// GET /models -- panel "test connection". Returns model ids.
    pub fn test_connection(&self) -> Result<Vec<String>, String> {
        let body = self.http("GET", &self.config.models_url(), None)?;
        let v: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| format!("models response not JSON: {e}"))?;
        Ok(v["data"].as_array().map(|a| a.iter()
            .filter_map(|m| m["id"].as_str().map(|s| s.to_string()))
            .collect()).unwrap_or_default())
    }
    /// POST /chat/completions; returns raw assistant content.
    pub fn chat(&self, messages: &[serde_json::Value])
        -> Result<String, String> {
        let req = serde_json::json!({
            "model": self.config.model, "messages": messages,
            "temperature": self.config.temperature, "stream": false,
        });
        let body = self.http("POST", &self.config.chat_url(),
            Some(&req.to_string()))?;
        extract_chat_content(&body)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn http(&self, method: &str, url: &str, body: Option<&str>)
        -> Result<String, String> {
        use std::io::{Read, Write};
        use std::net::ToSocketAddrs;
        let rest = url.strip_prefix("http://").ok_or_else(|| {
            if url.starts_with("https://") {
                "HTTPS endpoint not supported by core std HTTP; \
                 use a local http:// model endpoint".to_string()
            } else { format!("unsupported AI endpoint {url}") }
        })?;
        let (hostport, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let timeout = std::time::Duration::from_millis(
            self.config.timeout_ms.clamp(1_000, 120_000));
        let addr = hostport.to_socket_addrs()
            .map_err(|e| format!("AI endpoint resolve {hostport}: {e}"))?
            .next().ok_or_else(|| format!("AI endpoint {hostport} unresolved"))?;
        let mut stream = std::net::TcpStream::connect_timeout(&addr, timeout)
            .map_err(|e| format!("AI connect {hostport}: {e}"))?;
        stream.set_read_timeout(Some(timeout)).ok();
        stream.set_write_timeout(Some(timeout)).ok();
        let payload = body.unwrap_or("");
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: {hostport}\r\n\
             Content-Type: application/json\r\nAccept: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n",
            payload.len());
        if !self.config.api_key.is_empty() {
            req += &format!("Authorization: Bearer {}\r\n",
                self.config.api_key);
        }
        req += "\r\n"; req += payload;
        stream.write_all(req.as_bytes())
            .map_err(|e| format!("AI request write: {e}"))?;
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw)
            .map_err(|e| format!("AI response read (timeout {}ms?): {e}",
                self.config.timeout_ms))?;
        parse_http_response(&raw)
    }
    #[cfg(target_arch = "wasm32")]
    fn http(&self, _method: &str, _url: &str, _body: Option<&str>)
        -> Result<String, String> {
        Err("core HTTP unavailable in WASM; Pages client fetches directly".into())
    }
}
impl L3Provider for OpenAiCompatibleProvider {
    fn decide(&self, payload: &AiPayload) -> Result<L3Decision, String> {
        let content = self.chat(&payload.messages)?;
        parse_ai_direction(&content, &payload.valid_actions)
    }
}

/// Split an HTTP/1.1 response, honouring Content-Length and chunked.
pub fn parse_http_response(raw: &[u8]) -> Result<String, String> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text.split_once("\r\n\r\n")
        .ok_or("AI response: no HTTP headers")?;
    let status: u32 = head.split_whitespace().nth(1)
        .and_then(|s| s.parse().ok()).unwrap_or(0);
    let chunked = head.to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    let body = if chunked { decode_chunked(body) } else { body.to_string() };
    if !(200..300).contains(&status) {
        return Err(format!("AI HTTP {status}: {}",
            body.chars().take(240).collect::<String>()));
    }
    Ok(body)
}
fn decode_chunked(body: &str) -> String {
    let mut out = String::new(); let mut rest = body;
    loop {
        let Some((size_line, after)) = rest.split_once("\r\n") else { break };
        let Ok(size) = usize::from_str_radix(size_line.trim(), 16)
            else { break };
        if size == 0 { break; }
        let take = size.min(after.len());
        out.push_str(&after[..take]);
        rest = after[take..].strip_prefix("\r\n").unwrap_or(&after[take..]);
    }
    out
}
/// choices[0].message.content (string, or parts array).
pub fn extract_chat_content(body: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| format!("AI response not JSON: {e}"))?;
    if let Some(err) = v.get("error") {
        return Err(format!("AI provider error: {}",
            err.to_string().chars().take(240).collect::<String>()));
    }
    let content = &v["choices"][0]["message"]["content"];
    if let Some(s) = content.as_str() { return Ok(s.to_string()); }
    if let Some(parts) = content.as_array() {
        let joined: String = parts.iter()
            .filter_map(|p| p["text"].as_str()).collect();
        if !joined.is_empty() { return Ok(joined); }
    }
    Err("AI response has no choices[0].message.content".into())
}
/// Validate the model's intent JSON. Tolerates markdown fences and
/// prose around the object; focus_action must be a registered tool.
pub fn parse_ai_direction(content: &str, valid_actions: &[String])
    -> Result<L3Decision, String> {
    let json = extract_json_object(content)
        .ok_or("AI reply contains no JSON object")?;
    let v: serde_json::Value = serde_json::from_str(&json)
        .map_err(|e| format!("AI intent JSON invalid: {e}"))?;
    let goal = v.get("goal").or_else(|| v.get("goal_key"))
        .and_then(|g| g.as_str()).unwrap_or("").trim().to_string();
    if goal.is_empty() || goal.chars().count() > 120 {
        return Err("AI intent goal missing or too long".into());
    }
    let focus = v.get("focus_action").or_else(|| v.get("focus"))
        .or_else(|| v.get("action"));
    let focus_action = match focus {
        None | Some(serde_json::Value::Null) => None,
        Some(f) => {
            let f = f.as_str().ok_or("AI focus_action must be string/null")?;
            if f.is_empty() { None }
            else if valid_actions.iter().any(|a| a == f) {
                Some(f.to_string())
            } else {
                return Err(format!("AI focus_action {f} is not a registered tool"));
            }
        }
    };
    let rationale = v.get("rationale").or_else(|| v.get("reason"))
        .and_then(|r| r.as_str()).unwrap_or("")
        .chars().take(300).collect::<String>();
    Ok(L3Decision { goal, focus_action, rationale,
        raw_summary: content.trim().chars().take(240).collect() })
}
/// Validate a chat line: plain text or {"line": "..."}; strip
/// fences/quotes/narration, one line, capped length.
pub fn parse_ai_chat_line(content: &str) -> Result<String, String> {
    let mut text = content.trim().to_string();
    if let Some(json) = extract_json_object(&text) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) {
            if let Some(l) = v.get("line").or_else(|| v.get("text"))
                .and_then(|x| x.as_str()) {
                text = l.to_string();
            }
        }
    }
    let line = text.lines().map(|l| l.trim()
        .trim_matches('`').trim())
        .find(|l| !l.is_empty()).unwrap_or("")
        .trim_matches(|c| c == '"' || c == '「' || c == '」'
            || c == '\'' ).trim().to_string();
    if line.is_empty() { return Err("AI chat line empty".into()); }
    Ok(line.chars().take(80).collect())
}
fn extract_json_object(s: &str) -> Option<String> {
    let start = s.find('{')?;
    let mut depth = 0i32; let mut in_str = false; let mut esc = false;
    for (i, c) in s[start..].char_indices() {
        if in_str {
            if esc { esc = false; }
            else if c == '\\' { esc = true; }
            else if c == '"' { in_str = false; }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => { depth -= 1;
                if depth == 0 { return Some(s[start..start + i + 1].into()); } }
            _ => {}
        }
    }
    None
}

impl Sim {
    pub fn set_ai_config(&mut self, config: AiConfig) -> Result<(), String> {
        config.validate()?;
        self.ai_config = config;
        if !self.ai_config.enabled { self.ai_requests.clear(); }
        Ok(())
    }
    /// Queue a direction refresh. Auto triggers dedupe + cooldown
    /// (150 ticks/pawn/reason/detail); manual forces past cooldown.
    pub fn queue_ai_trigger(&mut self, pawn_id: u32, reason: &str,
                            detail: &str, force: bool) -> Option<u32> {
        if !self.pawns.iter().any(|p| p.id == pawn_id && p.alive) {
            return None;
        }
        if self.ai_requests.iter().any(|r| r.pawn_id == pawn_id
            && r.reason == reason && r.detail == detail) {
            return None;
        }
        let key = format!("{pawn_id}:{reason}:{detail}");
        if !force {
            if let Some(&last) = self.ai_last_trigger.get(&key) {
                if self.tick.saturating_sub(last) < 150 { return None; }
            }
        }
        self.ai_last_trigger.insert(key, self.tick);
        let id = self.next_ai_request_id; self.next_ai_request_id += 1;
        self.ai_requests.push(AiRequest { id, pawn_id,
            reason: reason.into(), detail: detail.into(),
            queued_tick: self.tick, status: "queued".into(),
            kind: "direction".into(), topic: String::new(),
            listener_id: None });
        Some(id)
    }
    /// Player manual trigger (panel button): one pawn or all alive.
    pub fn queue_ai_manual(&mut self, pawn_id: Option<u32>) -> usize {
        let ids: Vec<u32> = match pawn_id {
            Some(pid) => vec![pid],
            None => self.pawns.iter().filter(|p| p.alive)
                .map(|p| p.id).collect(),
        };
        ids.iter().filter_map(|&pid|
            self.queue_ai_trigger(pid, "manual", "player", true)).count()
    }
    /// Queue an AI chat line for a socialize completion. Throttled:
    /// AI must be enabled, per-pawn cooldown, colony pending cap,
    /// probability roll (params.ai). Template line already spoken,
    /// so a dropped/failed chat request changes nothing visible.
    pub fn queue_ai_chat(&mut self, pawn_id: u32,
                         listener_id: Option<u32>, topic: &str)
        -> Option<u32> {
        if !self.ai_config.enabled { return None; }
        let pi = self.pawns.iter().position(|p| p.id == pawn_id)?;
        if self.tick.saturating_sub(self.pawns[pi].last_chat_tick)
            < self.params.ai.chat_cooldown_ticks
            && self.pawns[pi].last_chat_tick != 0 { return None; }
        if self.ai_requests.iter()
            .filter(|r| r.kind == "chat").count()
            >= self.params.ai.chat_max_pending { return None; }
        if self.ai_requests.iter().any(|r|
            r.kind == "chat" && r.pawn_id == pawn_id) { return None; }
        let prob = self.params.ai.chat_probability.clamp(0.0, 1.0);
        if (self.rng.below(1000) as f32) >= prob * 1000.0 {
            return None;
        }
        self.pawns[pi].last_chat_tick = self.tick;
        let id = self.next_ai_request_id; self.next_ai_request_id += 1;
        self.ai_requests.push(AiRequest { id, pawn_id,
            reason: "socialize".into(), detail: topic.into(),
            queued_tick: self.tick, status: "queued".into(),
            kind: "chat".into(), topic: topic.into(), listener_id });
        Some(id)
    }

    /// Prompt assembly in the player's language, from the pawn's
    /// knowledge-bounded observation only.
    pub fn ai_payload(&self, req: &AiRequest) -> AiPayload {
        if req.kind == "chat" { return self.ai_chat_payload(req); }
        if req.kind == "player_dialogue" {
            return self.ai_dialogue_payload(req);
        }
        let obs = self.observation(req.pawn_id);
        let zh = self.locale.lang.starts_with("zh");
        let tools: Vec<serde_json::Value> = self.registry.tools_for_ai()
            .into_iter().map(|t| {
                let desc_key = format!("action.{}.desc",
                    t["name"].as_str().unwrap_or("").replace(':', "."));
                let desc = self.locale.tr(&desc_key);
                serde_json::json!({"name": t["name"],
                    "description": if desc == desc_key {
                        t["description"].clone()
                    } else { serde_json::json!(desc) },
                    "risk": t["risk"]})
            }).collect();
        let system = if zh {
            "你是殖民模擬遊戲中一名定居者的內心決策層（L3）。你只決定行為方向，\
             不逐步控制：遊戲模擬（L2）會把方向轉成日常工作，玩家可介入改向。\
             你只能根據觀察 JSON 中該角色親自知道的資訊判斷，不得假設未提供的全域狀態。\
             只回覆一個 JSON 物件，不要 markdown、不要解釋文字，格式：\
             {\"goal\":\"一句話目標\",\"focus_action\":\"工具名稱或 null\",\"rationale\":\"一句話理由\"}。\
             focus_action 必須是 tools 清單中的 name 或 null。goal 與 rationale 用繁體中文。"
        } else {
            "You are the inner decision layer (L3) of one settler in a colony \
             simulation. You set behavioural direction only, never step-by-step \
             control: the simulation (L2) turns direction into daily work and \
             the player may intervene. Judge only from what this character \
             personally knows in the observation JSON; never assume global \
             state that is not provided. Reply with exactly one JSON object, \
             no markdown, no prose: {\"goal\":\"one-sentence goal\",\
             \"focus_action\":\"tool name or null\",\"rationale\":\"one-sentence reason\"}. \
             focus_action must be a name from tools or null."
        };
        let user = format!("{}\n{}: {}\n{}: {}\n{}:\n{}",
            if zh { "為這名定居者決定接下來的行為方向。" }
            else { "Decide this settler's next behavioural direction." },
            if zh { "觸發原因" } else { "Trigger" }, req.reason,
            if zh { "細節" } else { "Detail" }, req.detail,
            if zh { "觀察（僅該角色所知）" } else { "Observation (only what this character knows)" },
            serde_json::json!({"observation": obs, "tools": tools}));
        AiPayload { request_id: req.id, pawn_id: req.pawn_id,
            reason: req.reason.clone(), kind: req.kind.clone(),
            observation: obs,
            messages: vec![
                serde_json::json!({"role": "system", "content": system}),
                serde_json::json!({"role": "user", "content": user})],
            valid_actions: self.registry.ids() }
    }
    /// Chat prompt: persona + topic + listener + own recent lines,
    /// knowledge-bounded like direction. One short spoken line.
    fn ai_chat_payload(&self, req: &AiRequest) -> AiPayload {
        let obs = self.observation(req.pawn_id);
        let zh = self.locale.lang.starts_with("zh");
        let listener = req.listener_id.and_then(|id|
            self.pawns.iter().find(|q| q.id == id));
        let rel = req.listener_id
            .map(|id| self.rel(req.pawn_id, id));
        let recent: Vec<String> = self.social_log.iter().rev()
            .filter(|e| e.pawn_id == req.pawn_id).take(3)
            .map(|e| e.text.clone()).collect();
        let system = if zh {
            "你是殖民模擬遊戲中的一名定居者，正在跟同伴聊天。\
             用第一人稱說一句自然的口語台詞，符合你的性格與近況，\
             只談你親自知道的事（觀察 JSON 內），不要提及遊戲、AI 或設定。\
             只回覆台詞本身，一句話、40 字以內，不要引號、不要旁白。"
        } else {
            "You are a settler in a colony simulation chatting with a \
             companion. Speak one natural first-person line matching \
             your personality and situation, only about what you \
             personally know (the observation JSON); never mention \
             the game, AI or settings. Reply with the line only, \
             one sentence, no quotes, no narration."
        };
        let user = format!("{}: {}\n{}: {}\n{}: {}\n{}: {:?}\n{}:\n{}",
            if zh { "話題" } else { "Topic" },
            self.locale.tr(&req.topic),
            if zh { "對話對象" } else { "Talking to" },
            listener.map(|l| l.name.clone())
                .unwrap_or_else(|| "-".into()),
            if zh { "你最近說過（避免重複）" }
            else { "You recently said (avoid repeating)" },
            recent.join(" / "),
            if zh { "關係（好感/信任）" } else { "Relationship" },
            rel.map(|r| (r.affection, r.trust)),
            if zh { "觀察（僅你所知）" }
            else { "Observation (only what you know)" },
            obs);
        AiPayload { request_id: req.id, pawn_id: req.pawn_id,
            reason: req.reason.clone(), kind: "chat".into(),
            observation: obs,
            messages: vec![
                serde_json::json!({"role": "system", "content": system}),
                serde_json::json!({"role": "user", "content": user})],
            valid_actions: vec![] }
    }

    /// Host takes up to `limit` queued requests (marks inflight).
    pub fn take_ai_requests(&mut self, limit: usize) -> Vec<AiPayload> {
        // direction requests first: chat must not starve L3 direction
        self.ai_requests.sort_by_key(|r| (match r.kind.as_str() {
            "direction" => 0, "player_dialogue" => 1, _ => 2 }, r.id));
        let mut out = vec![];
        for i in 0..self.ai_requests.len() {
            if out.len() >= limit { break; }
            if self.ai_requests[i].status == "queued" {
                self.ai_requests[i].status = "inflight".into();
                let req = self.ai_requests[i].clone();
                out.push(self.ai_payload(&req));
            }
        }
        out
    }
    fn apply_ai_decision(&mut self, req: &AiRequest, dec: L3Decision,
                         status: &str, model: &str, error: &str) {
        let _ = self.set_direction(req.pawn_id, &dec.goal,
            dec.focus_action.clone(), "l3");
        if let Some(p) = self.pawns.iter_mut()
            .find(|p| p.id == req.pawn_id) {
            if let Some(d) = p.direction.as_mut() {
                d.rationale = dec.rationale.clone();
                d.raw_summary = dec.raw_summary.clone();
                d.trigger = req.reason.clone();
                d.model = model.to_string();
            }
        }
        self.ai_audit.push(AiAudit { tick: self.tick,
            pawn_id: req.pawn_id, reason: req.reason.clone(),
            status: status.into(), goal: dec.goal,
            focus_action: dec.focus_action, rationale: dec.rationale,
            raw_summary: dec.raw_summary, model: model.into(),
            error: error.into() });
        if self.ai_audit.len() > 100 {
            self.ai_audit.drain(..self.ai_audit.len() - 100);
        }
        if status == "fallback" {
            self.emit("ai_fallback", Some(req.pawn_id),
                &[("reason", req.reason.clone()),
                  ("error", error.chars().take(120).collect())]);
        }
    }
    /// Host submits raw model content (or error). Invalid intent,
    /// timeout and provider errors all fall back to MockL3 so the
    /// pawn always ends with a usable direction.
    pub fn apply_ai_result(&mut self, request_id: u32,
                           content: Result<&str, &str>, model: &str)
        -> Result<(), String> {
        let pos = self.ai_requests.iter().position(|r| r.id == request_id)
            .ok_or_else(|| format!("ai request {request_id} not pending"))?;
        let req = self.ai_requests.remove(pos);
        if req.kind == "chat" {
            return self.apply_ai_chat_result(&req, content, model);
        }
        if req.kind == "player_dialogue" {
            return self.apply_ai_dialogue_result(&req, content, model);
        }
        let payload = self.ai_payload(&req);
        let parsed = content.map_err(|e| e.to_string()).and_then(|c|
            parse_ai_direction(c, &payload.valid_actions));
        match parsed {
            Ok(dec) => self.apply_ai_decision(&req, dec, "ok", model, ""),
            Err(e) => {
                let dec = MockL3.decide(&payload)
                    .unwrap_or(L3Decision { goal: "direction.stockpile_food".into(),
                        focus_action: Some("core:gather".into()),
                        rationale: String::new(), raw_summary: String::new() });
                self.apply_ai_decision(&req, dec, "fallback", model, &e);
            }
        }
        Ok(())
    }
    /// Commander dialogue prompt: the player is a distant commander
    /// on comms. Core already decided accept/refuse/effect (detail);
    /// the model only words the reply in character, knowledge-bound.
    fn ai_dialogue_payload(&self, req: &AiRequest) -> AiPayload {
        let obs = self.observation(req.pawn_id);
        let zh = self.locale.lang.starts_with("zh");
        let recent: Vec<String> = self.player_dialogue.iter().rev()
            .filter(|e| e.pawn_id == req.pawn_id).take(4)
            .map(|e| format!("{}: {}", e.role, e.text)).collect();
        let system = if zh {
            "你是殖民模擬遊戲中的一名定居者，正在透過通訊跟遠方的指揮官（玩家）對話。\
             系統已依你的性格、需求與關係決定這次回應的結果（見「已決定結果」），\
             你只能把結果用符合性格的口吻說出來，不得推翻結果、不得承諾結果以外的事。\
             只談你親自知道的事（觀察 JSON 內），不要提及遊戲、AI 或設定。\
             只回覆台詞本身，一到兩句、60 字以內，不要引號、不要旁白。"
        } else {
            "You are a settler in a colony simulation talking over \
             comms with the distant Commander (the player). The system \
             has already decided the outcome from your personality, \
             needs and relationship (see Decided outcome); word that \
             outcome in character, never overturn it or promise \
             anything beyond it. Only mention what you personally \
             know (the observation JSON); never mention the game, AI \
             or settings. Reply with the line only, one or two \
             sentences, no quotes, no narration."
        };
        let user = format!("{}: {}\n{}: {}\n{}:\n{}\n{}:\n{}",
            if zh { "指揮官說" } else { "Commander said" }, req.topic,
            if zh { "已決定結果（不得推翻）" }
            else { "Decided outcome (do not overturn)" }, req.detail,
            if zh { "最近對話" } else { "Recent dialogue" },
            recent.join("\n"),
            if zh { "觀察（僅你所知，含與指揮官的關係）" }
            else { "Observation (only what you know, incl. your                     relationship with the Commander)" },
            obs);
        AiPayload { request_id: req.id, pawn_id: req.pawn_id,
            reason: req.reason.clone(),
            kind: "player_dialogue".into(), observation: obs,
            messages: vec![
                serde_json::json!({"role": "system",
                    "content": system}),
                serde_json::json!({"role": "user",
                    "content": user})],
            valid_actions: vec![] }
    }
    fn apply_ai_dialogue_result(&mut self, req: &AiRequest,
                                content: Result<&str, &str>,
                                model: &str) -> Result<(), String> {
        let parsed = content.map_err(|e| e.to_string())
            .and_then(|c| parse_ai_chat_line(c));
        match parsed {
            Ok(line) => {
                let id = self.next_dialogue_id;
                self.next_dialogue_id += 1;
                self.player_dialogue.push(DialogueEntry {
                    id, tick: self.tick, pawn_id: req.pawn_id,
                    role: "pawn".into(), text: line.clone(),
                    source: "ai".into(), accepted: None,
                    effect: req.detail.clone() });
                if let Some(pi) = self.pawns.iter()
                    .position(|p| p.id == req.pawn_id) {
                    self.record_speech(pi, None,
                        "topic.player_dialogue", line.clone(),
                        "ai", model);
                }
                self.ai_audit.push(AiAudit { tick: self.tick,
                    pawn_id: req.pawn_id,
                    reason: "player_dialogue".into(),
                    status: "ok".into(), goal: req.topic.clone(),
                    focus_action: None, rationale: line,
                    raw_summary: String::new(), model: model.into(),
                    error: String::new() });
            }
            Err(e) => {
                // template reply already stands; audit fallback
                self.ai_audit.push(AiAudit { tick: self.tick,
                    pawn_id: req.pawn_id,
                    reason: "player_dialogue".into(),
                    status: "fallback".into(),
                    goal: req.topic.clone(), focus_action: None,
                    rationale: String::new(), raw_summary: String::new(),
                    model: model.into(), error: e });
            }
        }
        if self.ai_audit.len() > 100 {
            self.ai_audit.drain(..self.ai_audit.len() - 100);
        }
        Ok(())
    }
    fn apply_ai_chat_result(&mut self, req: &AiRequest,
                            content: Result<&str, &str>, model: &str)
        -> Result<(), String> {
        let parsed = content.map_err(|e| e.to_string())
            .and_then(|c| parse_ai_chat_line(c));
        match parsed {
            Ok(line) => {
                if let Some(pi) = self.pawns.iter()
                    .position(|p| p.id == req.pawn_id) {
                    self.record_speech(pi, req.listener_id,
                        &req.topic, line.clone(), "ai", model);
                }
                self.ai_audit.push(AiAudit { tick: self.tick,
                    pawn_id: req.pawn_id, reason: "socialize".into(),
                    status: "ok".into(), goal: req.topic.clone(),
                    focus_action: None, rationale: line,
                    raw_summary: String::new(), model: model.into(),
                    error: String::new() });
            }
            Err(e) => {
                // template line already spoken; just audit fallback
                self.ai_audit.push(AiAudit { tick: self.tick,
                    pawn_id: req.pawn_id, reason: "socialize".into(),
                    status: "fallback".into(), goal: req.topic.clone(),
                    focus_action: None, rationale: String::new(),
                    raw_summary: String::new(), model: model.into(),
                    error: e });
            }
        }
        if self.ai_audit.len() > 100 {
            self.ai_audit.drain(..self.ai_audit.len() - 100);
        }
        Ok(())
    }
    /// Synchronous provider path (tests / native hosts): ask, apply,
    /// fall back to Mock on any failure. Never leaves pawn directionless.
    pub fn apply_l3_direction(&mut self, pawn_id: u32,
                              provider: &dyn L3Provider) -> Result<(), String> {
        let req = AiRequest { id: u32::MAX, pawn_id,
            reason: "manual".into(), detail: "direct".into(),
            queued_tick: self.tick, status: "inflight".into(),
            kind: "direction".into(), topic: String::new(),
            listener_id: None };
        let payload = self.ai_payload(&req);
        match provider.decide(&payload) {
            Ok(dec) => { self.apply_ai_decision(&req, dec, "ok", "", ""); Ok(()) }
            Err(e) => {
                let dec = MockL3.decide(&payload)?;
                self.apply_ai_decision(&req, dec, "fallback", "", &e);
                Ok(())
            }
        }
    }
    /// Shared command entry (web POST /ai/* and Pages WASM cmd).
    /// op: config | manual | result. Test-connection is host-side.
    pub fn apply_ai_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        match v["op"].as_str().unwrap_or("") {
            "config" => {
                let mut cfg: AiConfig = serde_json::from_value(
                    v["config"].clone()).map_err(|e| e.to_string())?;
                // api_key is write-only: empty means keep existing
                if cfg.api_key.is_empty() {
                    cfg.api_key = self.ai_config.api_key.clone();
                }
                cfg.timeout_ms = cfg.timeout_ms.clamp(1_000, 120_000);
                self.set_ai_config(cfg)?;
                Ok(serde_json::json!({"enabled": self.ai_config.enabled,
                    "endpoint": self.ai_config.endpoint,
                    "model": self.ai_config.model}))
            }
            "manual" => {
                let n = self.queue_ai_manual(
                    v["pawn_id"].as_u64().map(|x| x as u32));
                Ok(serde_json::json!({"queued": n}))
            }
            "result" => {
                let id = v["request_id"].as_u64()
                    .ok_or("request_id required")? as u32;
                let model = v["model"].as_str().unwrap_or("");
                match v["content"].as_str() {
                    Some(c) => self.apply_ai_result(id, Ok(c), model)?,
                    None => self.apply_ai_result(id,
                        Err(v["error"].as_str().unwrap_or("ai error")), model)?,
                }
                Ok(serde_json::json!({"applied": id}))
            }
            other => Err(format!("unknown ai op {other}")),
        }
    }
    pub fn save_json(&self) -> String {
        serde_json::to_string(&serde_json::json!({
            // v2: three layers. v1 (single tiles array) still loads via
            // migration in load_json; floor-under-wall cannot be
            // recovered from v1 (it never stored it) and becomes grass.
            "save_version": 3, "tick": self.tick, "w": self.w, "h": self.h,
            "terrain": self.terrain.iter().map(|t| t.code()).collect::<Vec<_>>(),
            "objects": self.objects.iter().enumerate()
                .filter_map(|(i, o)| o.map(|k| serde_json::json!({
                    "x": (i as i32) % self.w, "y": (i as i32) / self.w,
                    "kind": k.code() }))).collect::<Vec<_>>(),
            "zones": self.zones.iter().enumerate()
                .filter_map(|(i, z)| z.map(|z| serde_json::json!({
                    "x": (i as i32) % self.w, "y": (i as i32) / self.w,
                    "kind": z.code() }))).collect::<Vec<_>>(),
            "pawns": self.pawns, "items": self.items, "blueprints": self.blueprints,
            "bills": self.bills, "next_bill_id": self.next_bill_id,
            "demolish_orders": self.demolish_orders,
            "designations": self.designations,
            "next_designation_id": self.next_designation_id,
            "research": {"points": self.research_points, "current": self.current_tech, "unlocked": self.unlocked_tech},
            "power": {"stored": self.power_stored, "gen": self.power_gen, "use": self.power_use, "cap": 200},
            "terminals": self.terminals, "has_terminal": self.has_terminal,
            "commitments": self.commitments,
            "relationships": self.relationships.iter().map(|(k, v)| (k.0, k.1, v)).collect::<Vec<_>>(),
            "log": self.log, "next_item_id": self.next_item_id,
            "object_state": self.object_state, "resources": self.resources,
            "growing_crop": self.growing_crop, "crops": self.crops,
            // AI config minus api_key (skip_serializing), audit trail
            "ai_config": self.ai_config, "ai_audit": self.ai_audit,
            "social_log": self.social_log,
            "player_dialogue": self.player_dialogue,
            "player_commitments": self.player_commitments,
            "next_dialogue_id": self.next_dialogue_id,
        })).unwrap()
    }
    pub fn load_json(&mut self, json: &str) -> Result<(), String> {
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let version = v["save_version"].as_u64().unwrap_or(0);
        if version != 1 && version != 2 && version != 3 {
            return Err(format!("unsupported save version {version}"));
        }
        self.tick = v["tick"].as_u64().unwrap_or(0);
        let n = (self.w * self.h) as usize;
        self.terrain = vec![Terrain::Grass; n];
        self.objects = vec![None; n];
        self.zones = vec![None; n];
        if version >= 2 {
            let terr = v["terrain"].as_array().ok_or("terrain")?;
            if terr.len() != n { return Err("terrain size mismatch".into()); }
            self.terrain = terr.iter()
                .map(|t| Terrain::from_code(t.as_u64().unwrap_or(0))).collect();
            for o in v["objects"].as_array().cloned().unwrap_or_default() {
                let (x, y) = (o["x"].as_i64().unwrap_or(-1) as i32,
                              o["y"].as_i64().unwrap_or(-1) as i32);
                if self.in_bounds(x, y) {
                    let i = self.idx(x, y);
                    self.objects[i] = ObjKind::from_code(o["kind"].as_u64().unwrap_or(0));
                }
            }
            for z in v["zones"].as_array().cloned().unwrap_or_default() {
                let (x, y) = (z["x"].as_i64().unwrap_or(-1) as i32,
                              z["y"].as_i64().unwrap_or(-1) as i32);
                if self.in_bounds(x, y) {
                    let i = self.idx(x, y);
                    self.zones[i] = ZoneKind::from_code(z["kind"].as_u64().unwrap_or(0));
                }
            }
        } else {
            // v1 migration: single code per cell splits into layers;
            // ground under objects/zones was never stored -> grass.
            let tiles = v["tiles"].as_array().ok_or("tiles")?;
            if tiles.len() != n { return Err("tiles size mismatch".into()); }
            for (i, t) in tiles.iter().enumerate() {
                match t.as_u64().unwrap_or(0) {
                    5 => self.zones[i] = Some(ZoneKind::Stockpile),
                    c => self.objects[i] = ObjKind::from_code(c),
                }
            }
        }
        self.pawns = serde_json::from_value(v["pawns"].clone()).map_err(|e| e.to_string())?;
        // old saves: night owls had no schedule field -> shifted preset
        for p in &mut self.pawns {
            if p.schedule.len() != 24 { p.schedule = default_schedule(); }
            if p.schedule == default_schedule()
                && p.attr.as_ref().map_or(false, |a|
                    a.traits.iter().any(|t| t == "night_owl")) {
                p.schedule = schedule_preset("night_owl").unwrap();
            }
        }
        self.items = serde_json::from_value(v["items"].clone()).map_err(|e| e.to_string())?;
        // Migration (Hu 2026-12-29): dirty_water renamed raw_water
        // (生水 fetched from river/well, purified at a stove).
        for s in &mut self.items {
            if s.item == "dirty_water" { s.item = "raw_water".into(); }
        }
        for p in &mut self.pawns {
            if let Some(n) = p.known_stock.remove("dirty_water") {
                *p.known_stock.entry("raw_water".into())
                    .or_insert(0) += n;
            }
        }
        self.blueprints = serde_json::from_value(v["blueprints"].clone()).map_err(|e| e.to_string())?;
        self.bills = serde_json::from_value(v["bills"].clone()).unwrap_or_default();
        self.demolish_orders = serde_json::from_value(
            v["demolish_orders"].clone()).unwrap_or_default();
        self.designations = serde_json::from_value(
            v["designations"].clone()).unwrap_or_default();
        self.next_designation_id = v["next_designation_id"].as_u64()
            .unwrap_or(self.designations.len() as u64) as u32;
        self.next_bill_id = v["next_bill_id"].as_u64()
            .unwrap_or(self.bills.len() as u64) as u32;
        self.commitments = serde_json::from_value(v["commitments"].clone()).map_err(|e| e.to_string())?;
        let rels: Vec<(u32, u32, Relationship)> =
            serde_json::from_value(v["relationships"].clone()).map_err(|e| e.to_string())?;
        self.relationships = rels.into_iter().map(|(a, b, r)| ((a, b), r)).collect();
        self.log = serde_json::from_value(v["log"].clone()).map_err(|e| e.to_string())?;
        self.next_item_id = v["next_item_id"].as_u64().unwrap_or(0) as u32;
        self.research_points = v["research"]["points"].as_f64().unwrap_or(0.0);
        self.current_tech = v["research"]["current"].as_str().map(|s| s.to_string());
        self.unlocked_tech = serde_json::from_value(
            v["research"]["unlocked"].clone()).unwrap_or_default();
        self.power_stored = v["power"]["stored"].as_f64().unwrap_or(50.0);
        self.terminals = serde_json::from_value(v["terminals"].clone()).unwrap_or_default();
        if self.terminals.is_empty() {
            // rebuild from object layer (v1 saves never stored terminals)
            for y in 0..self.h { for x in 0..self.w {
                if self.object_at(x, y) == Some(ObjKind::Terminal) {
                    self.terminals.push((x, y));
                }
            }}
        }
        self.has_terminal = v["has_terminal"].as_bool()
            .unwrap_or(!self.terminals.is_empty());
        // Migration (Hu 2026-12-29): trees no longer yield food.
        // Old saves drew every 5th tree as a berry bush; convert
        // exactly those cells to real BerryBush objects so the
        // visual and the gather rules agree, and reset plain-tree
        // yield from food to wood below.
        if version < 3 { for y in 0..self.h { for x in 0..self.w {
            if self.object_at(x, y) == Some(ObjKind::Tree)
                && (x * 31 + y * 17) % 5 == 4 {
                let i = self.idx(x, y);
                self.objects[i] = Some(ObjKind::BerryBush);
            }
        }} }
        self.object_state = serde_json::from_value(v["object_state"].clone()).unwrap_or_default();
        for y in 0..self.h { for x in 0..self.w {
            if self.object_at(x, y) == Some(ObjKind::Tree) {
                if let Some(st) = self.object_state
                    .get_mut(&format!("{x},{y}")) {
                    st.yield_item = Some("wood".into());
                    st.yield_count = 3;
                    st.regrow_at = None;
                    if st.max_durability < 100 {
                        st.durability = 100; st.max_durability = 100;
                        st.quantity = 1;
                    }
                }
            }
        }}
        // drop stale entries (e.g. v1 stockpile) and fill missing defaults
        let object_cells: std::collections::BTreeSet<String> = (0..self.h)
            .flat_map(|y| (0..self.w).map(move |x| (x, y)))
            .filter(|&(x, y)| self.object_at(x, y).is_some())
            .map(|(x, y)| format!("{x},{y}")).collect();
        self.object_state.retain(|k, _| object_cells.contains(k));
        for y in 0..self.h { for x in 0..self.w {
            if let Some(k) = self.object_at(x, y) {
                self.object_state.entry(format!("{x},{y}"))
                    .or_insert_with(|| ObjectState::for_kind(
                        k, self.params.objects.berry_charges));
            }
        }}
        self.resources = serde_json::from_value(v["resources"].clone()).unwrap_or_default();
        self.growing_crop = serde_json::from_value(
            v["growing_crop"].clone()).unwrap_or_default();
        self.crops = serde_json::from_value(
            v["crops"].clone()).unwrap_or_default();
        // growing zones from old saves get the default crop
        for y in 0..self.h { for x in 0..self.w {
            if self.zone_at(x, y) == Some(ZoneKind::Growing) {
                self.growing_crop.entry(format!("{x},{y}"))
                    .or_insert_with(|| "potato".into());
            }
        }}
        if let Ok(cfg) = serde_json::from_value::<AiConfig>(
            v["ai_config"].clone()) {
            // api_key never saved; host re-supplies it from settings
            self.ai_config = cfg;
        }
        self.ai_audit = serde_json::from_value(
            v["ai_audit"].clone()).unwrap_or_default();
        self.social_log = serde_json::from_value(
            v["social_log"].clone()).unwrap_or_default();
        self.player_dialogue = serde_json::from_value(
            v["player_dialogue"].clone()).unwrap_or_default();
        self.player_commitments = serde_json::from_value(
            v["player_commitments"].clone()).unwrap_or_default();
        self.next_dialogue_id = v["next_dialogue_id"].as_u64()
            .unwrap_or(self.player_dialogue.len() as u64) as u32;
        self.ai_requests.clear();
        self.dirty_tiles.clear();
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
                params: v["params"].clone(), source: "player".into() }); }
            Some("move") => { let _ = sim.order_move_object(
                v["from_x"].as_i64().unwrap_or(0) as i32,
                v["from_y"].as_i64().unwrap_or(0) as i32,
                v["x"].as_i64().unwrap_or(0) as i32,
                v["y"].as_i64().unwrap_or(0) as i32); }
            Some("goto") => { let _ = sim.order_goto(
                v["pawn_id"].as_u64().unwrap_or(0) as u32,
                v["x"].as_i64().unwrap_or(0) as i32,
                v["y"].as_i64().unwrap_or(0) as i32); }
            Some("tech") => { sim.choose_tech(v["id"].as_str().unwrap_or("")); }
            Some("blueprint") => {
                let (x, y) = (v["x"].as_i64().unwrap_or(0) as i32,
                              v["y"].as_i64().unwrap_or(0) as i32);
                if let Some(prefab) = v["prefab"].as_str() {
                    let _ = sim.place_prefab(prefab, x, y,
                        v["rotation"].as_u64().unwrap_or(0) as u32);
                } else {
                    let _ = sim.place_blueprint(
                        v["structure"].as_str().unwrap_or("wall"), x, y);
                } }
            Some("bill") => { let _ = sim.apply_bill_cmd(&v); }
            Some("build") => { let _ = sim.order_build(
                v["pawn_id"].as_u64().unwrap_or(0) as u32,
                v["x"].as_i64().unwrap_or(0) as i32,
                v["y"].as_i64().unwrap_or(0) as i32); }
            Some("work") => { let _ = sim.set_work_priority(
                v["pawn_id"].as_u64().unwrap_or(0) as u32,
                v["group"].as_str().unwrap_or(""),
                v["priority"].as_u64().unwrap_or(3) as u8); }
            Some("delete_zone") => {
                if let (Some(x2), Some(y2)) =
                    (v["x2"].as_i64(), v["y2"].as_i64()) {
                    sim.delete_zone_rect(
                        v["x"].as_i64().unwrap_or(0) as i32,
                        v["y"].as_i64().unwrap_or(0) as i32,
                        x2 as i32, y2 as i32);
                } else {
                    let _ = sim.delete_zone(
                        v["x"].as_i64().unwrap_or(0) as i32,
                        v["y"].as_i64().unwrap_or(0) as i32);
                } }
            Some("erase") => { sim.erase_rect(
                v["x"].as_i64().unwrap_or(0) as i32,
                v["y"].as_i64().unwrap_or(0) as i32,
                v["x2"].as_i64().unwrap_or(0) as i32,
                v["y2"].as_i64().unwrap_or(0) as i32); }
            Some("cancel_job") => { let _ = sim.cancel_pawn_job(
                v["pawn_id"].as_u64().unwrap_or(0) as u32); }
            Some("clear_direction") => { let _ = sim.clear_direction(
                v["pawn_id"].as_u64().unwrap_or(0) as u32); }
            Some("cancel_move") => { let _ = sim.cancel_move_object(
                v["x"].as_i64().unwrap_or(0) as i32,
                v["y"].as_i64().unwrap_or(0) as i32); }
            Some("schedule") | Some("assign") | Some("crop") => {
                let _ = sim.apply_assign_cmd(&v); }
            Some("designate") | Some("cancel_designation")
            | Some("prioritize") | Some("queue") => {
                let _ = sim.apply_designation_cmd(&v); }
            Some("cancel_demolish") => { let _ = sim.cancel_demolish(
                v["x"].as_i64().unwrap_or(0) as i32,
                v["y"].as_i64().unwrap_or(0) as i32); }
            Some("ai") => { let _ = sim.apply_ai_cmd(&v); }
            Some("dialogue") => { let _ = sim.apply_dialogue_cmd(&v); }
            Some("cancel_blueprint") => {
                if let Some(g) = v["group_id"].as_u64() {
                    let _ = sim.cancel_blueprint_group(g as u32);
                } else if let (Some(x), Some(y)) =
                    (v["x"].as_i64(), v["y"].as_i64()) {
                    if let Some(b) = sim.blueprints.iter()
                        .find(|b| !b.done && b.x == x as i32 && b.y == y as i32)
                        .map(|b| b.id) {
                        let _ = sim.cancel_blueprint(b);
                    }
                } else {
                    let _ = sim.cancel_blueprint(
                        v["id"].as_u64().unwrap_or(0) as u32);
                } }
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
    #[serde(default)] pub objects: ObjectParams,
    #[serde(default)] pub terrain: TerrainParams,
    #[serde(default)] pub daynight: DayNightParams,
    #[serde(default)] pub agriculture: AgricultureParams,
    #[serde(default)] pub ai: AiParams,
    #[serde(default)] pub water: WaterParams,
}
/// L3 direction strength + AI chat throttling (params.json "ai").
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct AiParams {
    /// Direction focus keeps producing until stock reaches
    /// production target x this multiplier (1 = old weak behaviour:
    /// direction went satiated almost immediately, Hu 2026-12-29).
    pub direction_target_multiplier: i64,
    /// Min ticks between AI chat requests for one pawn.
    pub chat_cooldown_ticks: u64,
    /// Probability a socialize completion asks the model for a line.
    pub chat_probability: f32,
    /// Max pending chat requests colony-wide (direction wins queue).
    pub chat_max_pending: usize,
    /// Speech bubble lifetime in ticks.
    pub speech_ttl_ticks: u64,
}
impl Default for AiParams { fn default() -> Self { AiParams {
    direction_target_multiplier: 4, chat_cooldown_ticks: 900,
    chat_probability: 0.6, chat_max_pending: 2,
    speech_ttl_ticks: 300 } } }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct AgricultureParams {
    pub days_per_season: u64, pub sow_work: u32, pub harvest_work: u32,
    pub fertility_grass: f32, pub fertility_dirt: f32,
    pub fertility_floor: f32, pub fertility_road: f32,
    pub fertility_sand: f32, pub fertility_shallow_water: f32,
    #[serde(default)] pub fertility_deep_water: f32,
}
impl Default for AgricultureParams { fn default() -> Self { AgricultureParams {
    days_per_season: 15, sow_work: 30, harvest_work: 30,
    fertility_grass: 0.7, fertility_dirt: 1.0, fertility_floor: 0.0,
    fertility_road: 0.0, fertility_sand: 0.25,
    fertility_shallow_water: 0.9, fertility_deep_water: 0.0 } } }
/// Water chain (params.json "water"): fetch raw water from a river
/// bank or well, purify at a stove with a pot. RimWorld's base game
/// has no drinking water (water systems come from mods); Nuwa makes
/// it a core survival chain (Hu 2026-12-29).
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct WaterParams {
    /// Work ticks to fill containers at a bank / well.
    pub fetch_work: u32,
    /// Raw water per fetch trip (purify uses 2 -> 2 clean).
    pub fetch_yield: i64,
    /// Raw-water buffer the colony tries to keep while clean water
    /// is below its production target.
    pub raw_water_target: i64,
}
impl Default for WaterParams { fn default() -> Self { WaterParams {
    fetch_work: 25, fetch_yield: 4, raw_water_target: 8 } } }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct DayNightParams { pub ticks_per_day: u64, pub night_start_hour: f32,
    pub night_end_hour: f32, pub night_sleep_threshold: f32,
    pub night_sleep_decay_multiplier: f32 }
impl Default for DayNightParams { fn default() -> Self { DayNightParams {
    ticks_per_day: 3600, night_start_hour: 22.0, night_end_hour: 6.0,
    night_sleep_threshold: 55.0, night_sleep_decay_multiplier: 1.6 } } }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct TerrainParams { pub grass: f32, pub dirt: f32, pub floor: f32,
    pub road: f32, pub sand: f32, pub shallow_water: f32 }
impl Default for TerrainParams { fn default() -> Self { TerrainParams {
    grass: 1.0, dirt: 1.0, floor: 0.9, road: 0.75, sand: 1.3,
    shallow_water: 1.6 } } }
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
pub struct ObjectParams {
    // legacy names kept so old mod params still parse; berry_* win
    #[serde(default)] pub tree_charges: i32,
    #[serde(default)] pub tree_regrow_ticks: u64,
    pub berry_charges: i32, pub berry_regrow_ticks: u64,
    pub mineral_quantity: i64, pub stone_node_quantity: i64 }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct KnowledgeParams { pub stock_query_requires_terminal: bool,
    pub witness_radius_multiplier: i32, pub terminal_radius: i32,
    /// Commander dialogue reach without a terminal: camp radius
    /// around the stockpile (near-field voice / camp comms).
    #[serde(default = "default_camp_comm_radius")]
    pub camp_comm_radius: i32 }
fn default_camp_comm_radius() -> i32 { 12 }
impl Default for KnowledgeParams { fn default() -> Self { KnowledgeParams {
    stock_query_requires_terminal: true, witness_radius_multiplier: 3,
    terminal_radius: 25, camp_comm_radius: 12 } } }
impl Default for ObjectParams { fn default() -> Self { ObjectParams {
    tree_charges: 3, tree_regrow_ticks: 1800,
    berry_charges: 3, berry_regrow_ticks: 1800,
    mineral_quantity: 5, stone_node_quantity: 8 } } }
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
            if st == "terminal" { self.set_object(51, 50, Some(ObjKind::Terminal)); self.has_terminal = true; self.terminals.push((51, 50)); }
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
