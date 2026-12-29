//! Nuwa simulation core (MVP increment 1).
//!
//! Deterministic tick simulation: grid world, pawns with needs, an Action
//! Registry that mod actions register into (and are thereby exposed to AI),
//! Utility AI (L2) job selection, structured Intents from L3 validated
//! against the registry, and a command log whose replay reproduces the
//! exact state hash. No LLM ever writes world state directly.
#![recursion_limit = "256"]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Build version injected by core/build.rs (git short SHA / CI env).
/// Carried in every snapshot so client badges show the core they are
/// actually talking to, never a hand-bumped string.
pub const VERSION: &str = env!("NUWA_VERSION");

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
    ResearchBench, Stove, CraftingBench, BerryBush, Well, SleepingBag,
    SolarPanel, WindTurbine, WoodGenerator, Battery, Relay, Sprinkler }
impl ObjKind {
    /// Snapshot codes kept stable from the old single-tile scheme
    /// (5 was stockpile, now a zone; see ZoneKind).
    pub fn code(self) -> u8 { match self { ObjKind::Tree=>1, ObjKind::Wall=>2,
        ObjKind::Bed=>3, ObjKind::Workbench=>4, ObjKind::Terminal=>6,
        ObjKind::Door=>8, ObjKind::Table=>9, ObjKind::Chair=>10,
        ObjKind::Lamp=>11, ObjKind::Heater=>12, ObjKind::WaterTank=>13,
        ObjKind::ResearchBench=>14, ObjKind::Stove=>15, ObjKind::CraftingBench=>16,
        ObjKind::BerryBush=>17, ObjKind::Well=>18, ObjKind::SleepingBag=>19,
        ObjKind::SolarPanel=>20, ObjKind::WindTurbine=>21,
        ObjKind::WoodGenerator=>22, ObjKind::Battery=>23,
        ObjKind::Relay=>24, ObjKind::Sprinkler=>25 } }
    pub fn from_code(c: u64) -> Option<ObjKind> { match c { 1=>Some(ObjKind::Tree),
        2=>Some(ObjKind::Wall), 3=>Some(ObjKind::Bed), 4=>Some(ObjKind::Workbench),
        6=>Some(ObjKind::Terminal), 8=>Some(ObjKind::Door), 9=>Some(ObjKind::Table),
        10=>Some(ObjKind::Chair), 11=>Some(ObjKind::Lamp), 12=>Some(ObjKind::Heater),
        13=>Some(ObjKind::WaterTank), 14=>Some(ObjKind::ResearchBench), 19=>Some(ObjKind::SleepingBag),
        15=>Some(ObjKind::Stove), 16=>Some(ObjKind::CraftingBench),
        17=>Some(ObjKind::BerryBush), 18=>Some(ObjKind::Well),
        20=>Some(ObjKind::SolarPanel), 21=>Some(ObjKind::WindTurbine),
        22=>Some(ObjKind::WoodGenerator), 23=>Some(ObjKind::Battery),
        24=>Some(ObjKind::Relay),
        25=>Some(ObjKind::Sprinkler), _=>None } }
    /// Object move factor; None = impassable. Doors/chairs/lamps are
    /// passable furniture; tables/heaters/tanks block their cell.
    pub fn move_factor(self) -> Option<f32> { match self {
        ObjKind::Tree => Some(1.5), ObjKind::BerryBush => Some(1.2),
        ObjKind::Bed => Some(1.2), ObjKind::SleepingBag => Some(1.0),
        ObjKind::Door => Some(1.1), ObjKind::Chair | ObjKind::Lamp => Some(1.0),
        ObjKind::Wall | ObjKind::Workbench | ObjKind::Terminal
        | ObjKind::Table | ObjKind::Heater | ObjKind::WaterTank
        | ObjKind::ResearchBench | ObjKind::Stove
        | ObjKind::CraftingBench | ObjKind::Well
        | ObjKind::SolarPanel | ObjKind::WindTurbine
        | ObjKind::WoodGenerator | ObjKind::Battery
        | ObjKind::Relay | ObjKind::Sprinkler => None } }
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
        "sleeping_bag" => Some(ObjKind::SleepingBag),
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
        // sleeping bag is a low-comfort bed (starting camp, Hu
        // 2026-12-29: 開局睡袋不是床)
        || (station == "bed" && kind == ObjKind::SleepingBag)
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
    /// Social focus (Hu 2026-12-29): the settler this pawn is
    /// currently interacting with / attending to. Conversation,
    /// replies and relationship changes revolve around the focus;
    /// switching has a cooldown (params.social).
    #[serde(default)] pub social_focus: Option<u32>,
    #[serde(default)] pub focus_since: u64,
    #[serde(default)] pub last_focus_switch: u64,
    /// Mood breakdown (inspector): (source key, value) list that
    /// sums (clamped) to mood. Recomputed every tick.
    #[serde(default)] pub mood_sources: Vec<(String, f32)>,
    /// Lingering sleep thought (RW): slept outdoors / in a bag /
    /// own bed indoors, value applied until the expiry tick.
    #[serde(default)] pub sleep_thought: Option<(String, f32, u64)>,
    /// Social capital (Hu 2026-12-29): commander trust converts
    /// into status/influence among settlers; jealousy/defiance
    /// are the shadow side. Faction is emergent, not assigned by
    /// the player. Mission reward is ONLY this social layer --
    /// never physical goods conjured from nothing.
    #[serde(default)] pub social_status: f32,
    #[serde(default)] pub social_influence: f32,
    #[serde(default)] pub jealousy: f32,
    #[serde(default)] pub defiance: f32,
    #[serde(default)] pub faction: Option<String>,
    #[serde(default)] pub mission_thought: Option<(String, f32, u64)>,
    /// Drafted (徵召, combat precursor): stops autonomous work and
    /// socialising; only direct player orders (goto / prioritize /
    /// player intent / queued player orders) move this pawn, and
    /// schedule blocks no longer send it to bed. Undrafting resumes
    /// normal L2 behaviour.
    #[serde(default)] pub drafted: bool,
    /// Medical policy (Inspector health tab): which medicine tier
    /// may be used on this pawn when treatment exists:
    /// "none" | "herbal" | "advanced". Stored preference for now --
    /// there is no injury/treatment system yet, so it has no
    /// simulation effect beyond being saved and shown (honest
    /// placeholder, same as outfit_policy).
    #[serde(default = "default_medical_policy")]
    pub medical_policy: String,
    /// Fractional movement accumulator: weather (rain/snow/wind
    /// outdoors) and species move_speed scale how often a cell
    /// step actually happens. 1.0 = one cell this tick.
    #[serde(default)] pub move_acc: f32,
    /// Real injury/illness conditions (medical system): severity,
    /// bleeding, immunity/recovery and last treatment quality.
    /// Empty = healthy; starvation/exhaustion remain derived
    /// need states in pawn_health(), not stored conditions.
    #[serde(default)] pub conditions: Vec<HealthCondition>,
    /// Worn clothing item (clothing | leather_clothing), tailored
    /// from wool cloth / hunted leather. None = no clothing yet.
    #[serde(default)] pub clothing: Option<String>,
    /// Installed prosthetics / implants (義肢/植入):
    /// prosthetic_arm | prosthetic_leg | neural_implant.
    #[serde(default)] pub prosthetics: Vec<String>,
    /// Away on an expedition (multi-map skeleton): off the home
    /// map, excluded from dispatch/needs/social until return.
    #[serde(default)] pub away: bool,
    #[serde(default)] pub expedition_id: Option<u32>,
    /// Current foreman assignment (組長主動分工), if accepted.
    #[serde(default)] pub leader_assignment: Option<LeaderAssignment>,
    /// Equipped weapon item id: None | "club" | "bow" (combat).
    /// Crafted at a crafting bench, equipped by player command;
    /// unequipping / swapping returns the old weapon as an item.
    #[serde(default)] pub weapon: Option<String>,
    /// Explicit player attack order target (hostile id). Drafted
    /// pawns without one auto-attack the nearest hostile in range;
    /// with one they chase it until it is in weapon range.
    #[serde(default)] pub attack_target: Option<u32>,
    /// Tick at which this pawn may attack again (weapon cooldown).
    #[serde(default)] pub next_attack_tick: u64,
}

/// One stored medical condition. kind: injury | burn | illness.
/// severity/progress/immunity are 0..1; bleeding is severity lost
/// per day if untreated. treated_quality is the last tend quality
/// (None = never tended); it speeds recovery and stops bleeding.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthCondition {
    pub kind: String,
    /// Body part hit: "head" | "torso" | "arm" | "leg"
    /// (old saves default to torso).
    #[serde(default = "default_body_part")] pub body_part: String,
    pub severity: f32,
    #[serde(default)] pub bleeding: f32,
    #[serde(default)] pub immunity: f32,
    #[serde(default)] pub treated_quality: Option<f32>,
    #[serde(default)] pub since_tick: u64,
    #[serde(default)] pub source: String,
}

/// Core animal (wildlife / livestock / pet). Deterministic
/// movement from tick+id hashing; taming is a pawn job, products
/// (egg/milk/wool) spawn as real item stacks.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Animal {
    pub id: u32,
    pub species: String, // rabbit|chicken|fox|deer|goat
    pub x: i32, pub y: i32,
    #[serde(default = "default_animal_health")] pub health: f32,
    #[serde(default = "default_animal_hunger")] pub hunger: f32,
    #[serde(default)] pub tamed: bool,
    #[serde(default)] pub owner_id: Option<u32>,
    #[serde(default)] pub bond: f32,
    #[serde(default)] pub tame_progress: f32,
    #[serde(default)] pub tame_designated: bool,
    /// Player designations: hunt (wild) / slaughter (tamed).
    #[serde(default)] pub hunt_designated: bool,
    #[serde(default)] pub slaughter_designated: bool,
    #[serde(default)] pub next_product_tick: u64,
    #[serde(default)] pub last_move_tick: u64,
}
fn default_body_part() -> String { "torso".into() }
pub const BODY_PARTS: &[&str] = &["head", "torso", "arm", "leg"];
fn default_animal_health() -> f32 { 100.0 }
fn default_animal_hunger() -> f32 { 80.0 }
pub fn animal_product(species: &str) -> Option<&'static str> {
    match species { "chicken" => Some("egg"), "goat" => Some("milk"),
        "rabbit" => Some("wool"), _ => None }
}
/// Meat / leather yield when hunted or slaughtered.
pub fn animal_yield(species: &str) -> (i64, i64) {
    match species { "chicken" => (2, 0), "rabbit" => (2, 1),
        "fox" => (3, 2), "goat" => (6, 2), "deer" => (8, 3),
        _ => (1, 0) }
}
pub fn animal_tame_difficulty(species: &str) -> f32 {
    match species { "chicken" => 0.7, "rabbit" => 0.85,
        "goat" => 1.0, "fox" => 1.5, "deer" => 1.8, _ => 1.0 }
}

/// Hostile entity (combat): a wolf or a raider spawned by a raid
/// incident. Moves toward the nearest standing settler and attacks
/// in range; stats come from params.combat by kind. Death drops
/// loot items (wolf: meat/leather, raider: club/batteries).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hostile {
    pub id: u32,
    /// "wolf" | "raider"
    pub kind: String,
    pub x: i32, pub y: i32,
    pub health: f32,
    pub max_health: f32,
    /// Raid incident this hostile belongs to (None = standalone).
    #[serde(default)] pub raid_id: Option<u32>,
    #[serde(default)] pub target_pawn_id: Option<u32>,
    #[serde(default)] pub next_attack_tick: u64,
    #[serde(default)] pub last_move_tick: u64,
}
pub const HOSTILE_KINDS: &[&str] = &["wolf", "raider"];
pub const WEAPONS: &[&str] = &["club", "bow"];

/// Deterministic refugee preview generated when the incident
/// spawns and stored on it, so the player sees exactly who they
/// are accepting: accept builds the pawn from this same data
/// (skills / traits / personality never re-roll).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RefugeePreview {
    pub name: String,
    pub background: String,
    #[serde(default = "default_refugee_species")]
    pub species: String,
    #[serde(default)] pub age: u16,
    /// All 12 skills: id -> {level, xp, passion}.
    pub skills: BTreeMap<String, Skill>,
    pub traits: Vec<String>,
    /// Human-readable personality summary (client display).
    pub personality: String,
    /// Numeric personality the accepted pawn actually gets.
    #[serde(default)] pub personality_scores: Personality,
}
fn default_refugee_species() -> String { "Human".into() }

/// Visiting trade caravan. All settlement is in standard_battery
/// items (ADR: standard batteries are the trade equivalent);
/// prices fluctuate deterministically per visit.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Caravan {
    pub id: u32,
    pub name: String,
    pub x: i32, pub y: i32,
    pub arrived_tick: u64,
    pub leaves_tick: u64,
    #[serde(default)] pub stock: BTreeMap<String, i64>,
    /// Buy price per unit, in standard batteries.
    #[serde(default)] pub prices: BTreeMap<String, f32>,
}

/// Remote order placed over comms (terminal / relay): paid in
/// standard batteries up front, delivered to the stockpile after
/// a delay. No caravan needs to be present.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RemoteOrder {
    pub id: u32,
    pub item: String,
    pub count: i64,
    pub cost: i64,
    #[serde(default)] pub fee: i64,
    pub placed_tick: u64,
    pub eta_tick: u64,
    /// pending | delivered | cancelled
    pub status: String,
}

/// Emergent-faction demand (訴求): a faction asks the commander
/// for something concrete; accepting creates a real obligation
/// judged from world state, refusing/ignoring costs trust and
/// raises defiance. Rewards are social only, never goods.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FactionDemand {
    pub id: u32,
    pub faction: String,
    /// rest | food_security | medical_care | recognition |
    /// water_security
    pub kind: String,
    /// pending | accepted | fulfilled | refused | expired
    pub status: String,
    pub created_tick: u64,
    pub deadline_tick: u64,
    #[serde(default)] pub members: Vec<u32>,
    #[serde(default)] pub support: f32,
    #[serde(default)] pub target_count: i64,
    #[serde(default)] pub baseline_count: i64,
}
/// Foreman active assignment (組長主動分工): the leader picks a
/// shortage-driven focus for a settler; acceptance depends on
/// trust/obedience, refusal feeds jealousy/defiance. Auditable.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LeaderAssignment {
    pub leader_id: u32,
    pub action_id: String,
    pub reason: String,
    pub assigned_tick: u64,
    pub expires_tick: u64,
    /// accepted | refused | completed | expired
    pub status: String,
}
/// Multi-map expedition skeleton (多地圖遠征): destination is a
/// generated map site (seed/biome/known resources), party leaves
/// the home map with supplies, returns after ETA with findings.
/// Destination is NOT a full live simulation yet (honest skeleton).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapSite {
    pub id: u32,
    pub name: String,
    pub seed: u64,
    pub biome: String,
    #[serde(default)] pub known_resources: Vec<String>,
    /// home | unexplored | explored
    pub status: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Expedition {
    pub id: u32,
    pub name: String,
    pub map_id: u32,
    pub destination: String,
    pub seed: u64,
    pub biome: String,
    #[serde(default)] pub member_ids: Vec<u32>,
    #[serde(default)] pub supplies: BTreeMap<String, i64>,
    pub depart_tick: u64,
    pub eta_tick: u64,
    /// travelling | exploring | returning | completed | recalled
    pub status: String,
    #[serde(default)] pub findings: Vec<String>,
    /// Recall anchor for the live map_preview party position:
    /// progress (0..1) when recalled, so the party walks back
    /// from where it actually was instead of jumping.
    #[serde(default)] pub recall_tick: Option<u64>,
    #[serde(default)] pub recall_progress: f32,
}
pub fn default_medical_policy() -> String { "herbal".into() }
pub const MEDICAL_POLICIES: &[&str] = &["none", "herbal", "advanced"];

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
    "production", "research", "medical", "animals", "social"];
pub fn default_work_priorities() -> BTreeMap<String, u8> {
    [("construction", 2), ("hauling", 2), ("gathering", 3),
     ("production", 3), ("research", 4), ("medical", 2),
     ("animals", 3), ("social", 4)]
        .iter().map(|(k, v)| (k.to_string(), *v)).collect()
}
/// Which work group an action belongs to (None = survival / direct order,
/// never gated by priorities).
pub fn action_work_group(action_id: &str) -> Option<&'static str> {
    Some(match action_id {
        "core:build_blueprint" | "core:deliver" | "core:build_wall"
        | "core:demolish" | "core:move_object" | "core:extinguish"
        | "core:repair_object" => "construction",
        "core:haul" => "hauling",
        "core:chop" | "core:gather" | "core:mine" | "core:fetch_water"
        | "core:sow" | "core:harvest" => "gathering",
        "core:bill" => "production",
        "core:research" => "research",
        "core:treat" | "core:install_prosthetic" => "medical",
        "core:tame" | "core:hunt" | "core:slaughter" => "animals",
        "core:rescue" => "medical",
        "core:irrigate" => "gathering",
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
    /// Patient pawn id (core:treat) / animal id (core:tame).
    #[serde(default)] pub target_id: Option<u32>,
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
    /// Water tank contents (ONI reservoir, Hu 2026-12-29): one fluid
    /// per tank -- raw_water OR clean_water, never mixed. An empty
    /// tank accepts either; the type locks until it drains to zero,
    /// so raw and clean need separate tanks (分缸). Capacity is
    /// params.water.tank_capacity.
    #[serde(default)] pub stored_item: Option<String>,
    #[serde(default)] pub stored_count: i64,
    /// Fault accumulation (Hu 2026-12-29): every use rolls against
    /// a probability that grows with uses since maintenance;
    /// maintenance/repair resets it. Fire (stove/heater/lamp/
    /// stations) and tank breakage/leak are the two incidents.
    #[serde(default)] pub uses: u64,
    #[serde(default)] pub uses_since_maintenance: u64,
    #[serde(default)] pub burning: bool,
    #[serde(default)] pub broken: bool,
    /// Wood-generator fuel buffer, in wood units. Auto-refuelled
    /// from colony wood stock; fractional burn is deterministic.
    #[serde(default)] pub fuel: f64,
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
            ObjKind::SleepingBag => (40, 1, None, 0),
            ObjKind::SolarPanel => (100, 1, None, 0),
            ObjKind::WindTurbine => (120, 1, None, 0),
            ObjKind::WoodGenerator => (150, 1, None, 0),
            ObjKind::Battery => (100, 1, None, 0),
            ObjKind::Relay => (100, 1, None, 0),
            ObjKind::Sprinkler => (80, 1, None, 0),
        };
        ObjectState { durability, max_durability: durability, quantity,
            yield_item, yield_count, regrow_at: None,
            material: if k == ObjKind::Wall {
                Some("wood".into()) } else { None },
            stored_item: None, stored_count: 0, uses: 0,
            uses_since_maintenance: 0, burning: false, broken: false, fuel: 0.0 }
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
    /// Soil moisture 0..1: rain and irrigation raise it, time
    /// dries it; growth scales with moisture (灌溉).
    #[serde(default = "default_crop_moisture")] pub moisture: f32,
}
fn default_crop_moisture() -> f32 { 0.35 }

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
        mk("core:extinguish", "Beat out a fire on a burning object.", 30, "any", &[], &[]),
        mk("core:repair_object", "Maintain or repair an object; resets fault risk, fixes tank leaks.", 50, "any", &[], &[]),
        mk("core:drink_water", "Drink clean water to restore mood and safety.", 10, "stockpile", &[("clean_water", 1)], &[]),
        mk("core:treat", "Tend a sick or injured settler; medicine use follows their medical policy.", 60, "any", &[], &[]),
        mk("core:tame", "Tame a wild animal with food and patience.", 60, "any", &[], &[]),
        mk("core:hunt", "Hunt a designated wild animal for meat and leather.", 45, "any", &[], &[]),
        mk("core:slaughter", "Slaughter a designated tamed animal for meat and leather.", 50, "any", &[], &[]),
        mk("core:rescue", "Carry a downed settler to a bed for treatment and rest.", 20, "any", &[], &[]),
        mk("core:install_prosthetic", "Install a prosthetic or implant on a settler; medical work.", 90, "any", &[], &[]),
        mk("core:irrigate", "Irrigate dry crops with clean water to speed growth.", 30, "any", &[("clean_water", 1)], &[]),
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

// ---------- save system settings (Hu 2026-12-29) ----------
// Core owns the RULES (mode, autosave cadence, when an autosave is
// due, save meta); the host owns storage (server: files under
// saves/; Pages: localStorage + export/import JSON). Core never
// does file I/O, so step() stays deterministic.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveSettings {
    /// "free" = many slots, reload anytime.
    /// "ironman" = commitment mode: one slot, autosave overwrites
    /// it, no going back to an older state (RW commitment mode).
    #[serde(default = "default_save_mode")] pub mode: String,
    /// "off" | "daily" | "half_daily" | "event"
    /// (event = structure completed / tech unlocked / pawn died).
    #[serde(default = "default_autosave")] pub autosave: String,
}
fn default_save_mode() -> String { "free".into() }
fn default_autosave() -> String { "daily".into() }
impl Default for SaveSettings { fn default() -> Self {
    SaveSettings { mode: default_save_mode(),
                   autosave: default_autosave() } } }

/// Incident / event-system skeleton (Hu 2026-12-29): fire and
/// water-tank breakage first. Incidents carry a location so the
/// client can jump the camera to them (camera focus, spec).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Incident {
    pub id: u32,
    pub kind: String, // "fire" | "tank_leak"
    pub x: i32, pub y: i32,
    pub started_tick: u64,
    pub status: String, // "active" | "pending" | "resolved"
    #[serde(default)] pub resolved_tick: Option<u64>,
    /// Refugee name / equipment structure / caravan name.
    #[serde(default)] pub name: String,
    #[serde(default)] pub expires_tick: Option<u64>,
    #[serde(default)] pub detail: String,
    /// Refugee preview (kind == "refugee"); None otherwise and
    /// for refugee incidents from old saves.
    #[serde(default)] pub preview: Option<RefugeePreview>,
}

/// One detected room: enclosed region (walls/doors), purpose from
/// furniture (ONI/RW room bonuses), for indoor/outdoor logic.
#[derive(Clone, Debug)]
pub struct RoomInfo {
    pub id: i32,
    pub label_key: String,
    pub purpose: String, // bedroom|cabin|workshop|kitchen|dining|storage|room
    pub cells: usize,
    pub cx: f32, pub cy: f32,
    pub x: i32, pub y: i32, pub w: i32, pub h: i32,
    pub beds: usize,
}

/// Commander mission (Hu 2026-12-29): player publishes a goal in
/// natural language or from templates; core parses it into
/// blueprints/work decomposition, settlers execute through the
/// normal blueprint/logistics systems, progress + completion are
/// judged from world state. Reward is social only (trust /
/// affection / mood / status / influence / commitment fulfilment)
/// -- never physical goods. Campaign/story missions are a
/// separate system (spec), not this.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mission {
    pub id: u32,
    pub title: String,
    pub kind: String, // house|workshop|beds|water_tank
    pub target_count: i64,
    pub status: String, // active|completed|cancelled
    pub created_tick: u64,
    #[serde(default)] pub completed_tick: Option<u64>,
    #[serde(default)] pub blueprint_ids: Vec<u32>,
    #[serde(default)] pub group_ids: Vec<u32>,
    #[serde(default)] pub anchors: Vec<(i32, i32)>,
    #[serde(default)] pub steps: Vec<String>,
    #[serde(default)] pub contributions: BTreeMap<String, i64>,
    #[serde(default)] pub reward_trust: f32,
}

/// Weather (天氣/氣溫): one colony-wide state, re-rolled on a
/// deterministic separate RNG stream (seeded from the world seed,
/// state saved + hashed) at params.weather intervals. Kind chances
/// are seasonal (winter snow, summer rain); temperature itself is
/// derived in outdoor_temp() = seasonal + day/night + weather
/// delta, so snapshot.weather.temperature_c always agrees with
/// snapshot.outdoor_temp. Effects: outdoor move speed, outdoor
/// mood, crop growth, fire spread, wind-turbine output.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Weather {
    /// "clear" | "rain" | "snow" | "wind"
    #[serde(default = "default_weather_kind")] pub kind: String,
    /// 0..1 precipitation intensity (0 unless rain/snow)
    #[serde(default)] pub precipitation: f32,
    /// m/s
    #[serde(default = "default_wind_speed")] pub wind_speed: f32,
    #[serde(default)] pub since_tick: u64,
    #[serde(default)] pub next_change_tick: u64,
    /// Weather RNG stream position (deterministic, saved).
    #[serde(default)] pub rng_state: u64,
}
fn default_weather_kind() -> String { "clear".into() }
fn default_wind_speed() -> f32 { 2.0 }
impl Default for Weather { fn default() -> Self { Weather {
    kind: default_weather_kind(), precipitation: 0.0,
    wind_speed: default_wind_speed(), since_tick: 0,
    next_change_tick: 0, rng_state: 0 } } }
pub const WEATHER_KINDS: &[&str] = &["clear", "rain", "snow", "wind"];
/// Roll one weather state for a season. Pure function of the RNG
/// stream + params, so replay/save-load reproduce it exactly.
fn roll_weather(rng: &mut Rng, season: &str, p: &WeatherParams,
                tick: u64) -> Weather {
    let (rain, snow) = match season {
        "summer" => (p.summer_rain_chance, p.summer_snow_chance),
        "autumn" => (p.autumn_rain_chance, p.autumn_snow_chance),
        "winter" => (p.winter_rain_chance, p.winter_snow_chance),
        _ => (p.spring_rain_chance, p.spring_snow_chance),
    };
    let snow = snow.clamp(0.0, 1.0);
    let rain = rain.clamp(0.0, 1.0);
    let wind = p.wind_chance.clamp(0.0, 1.0);
    let frac = |rng: &mut Rng| rng.below(10000) as f32 / 10000.0;
    let r = frac(rng);
    let kind = if r < snow { "snow" }
        else if r < snow + rain { "rain" }
        else if r < snow + rain + wind { "wind" }
        else { "clear" };
    let precipitation = match kind {
        "rain" => 0.3 + 0.7 * frac(rng),
        "snow" => 0.2 + 0.7 * frac(rng),
        _ => 0.0,
    };
    let wind_speed = match kind {
        "wind" => p.wind_weather_speed * (0.8 + 0.6 * frac(rng)),
        "rain" => p.base_wind_speed + 2.0 + 4.0 * frac(rng),
        "snow" => p.base_wind_speed + 1.0 + 3.0 * frac(rng),
        _ => p.base_wind_speed * (0.5 + frac(rng)),
    };
    let lo = p.change_interval_min_ticks.max(1);
    let hi = p.change_interval_max_ticks.max(lo);
    let interval = lo + rng.below(hi - lo + 1);
    Weather { kind: kind.into(), precipitation, wind_speed,
              since_tick: tick, next_change_tick: tick + interval,
              rng_state: rng.0 }
}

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
    pub power_cap: f64,
    pub power_outage: bool,
    pub power_solar: f64,
    pub power_wind: f64,
    pub power_wood: f64,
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
    pub incidents: Vec<Incident>,
    pub next_incident_id: u32,
    /// Derived indoor map: room id per cell, -1 = outdoors.
    /// Recomputed when walls/doors change (rooms_dirty).
    pub room_map: Vec<i32>,
    pub room_infos: Vec<RoomInfo>,
    pub rooms_dirty: bool,
    pub save_settings: SaveSettings,
    /// Set by step()/emit() when an autosave is due; the host
    /// writes the slot and clears it (take_autosave_due).
    pub autosave_due: bool,
    pub last_autosave_tick: u64,
    pub missions: Vec<Mission>,
    pub next_mission_id: u32,
    /// Elected settler leader (social capital, not player-appointed
    /// by default): influence/status/respect/commander trust.
    pub leader_id: Option<u32>,
    pub last_election_tick: u64,
    pub weather: Weather,
    pub animals: Vec<Animal>,
    pub next_animal_id: u32,
    pub caravan: Option<Caravan>,
    pub next_caravan_tick: u64,
    pub caravan_seq: u32,
    pub faction_demands: Vec<FactionDemand>,
    pub next_faction_demand_id: u32,
    pub last_faction_demand_tick: u64,
    /// Foreman (組長): elected by settler votes by default; the
    /// player may appoint, which overrides elections until the
    /// appointment is cleared (both coexist, Hu 2026-12-28).
    pub leader_mode: String,
    pub appointed_leader_id: Option<u32>,
    pub remote_orders: Vec<RemoteOrder>,
    pub next_remote_order_id: u32,
    pub expeditions: Vec<Expedition>,
    pub next_expedition_id: u32,
    pub maps: Vec<MapSite>,
    pub next_map_id: u32,
    pub next_event_tick: u64,
    pub event_seq: u32,
    pub last_leader_assignment_tick: u64,
    pub leader_assignment_history: Vec<LeaderAssignment>,
    /// World seed this sim was generated from (seed sharing:
    /// snapshot share_code encodes it with a checksum).
    pub world_seed: u64,
    /// Live hostiles (wolves / raiders from raid incidents).
    pub hostiles: Vec<Hostile>,
    pub next_hostile_id: u32,
    pub next_raid_tick: u64,
    pub raid_seq: u32,
    /// Event-driven tutorial progress (mods/tutorial steps).
    pub tutorial: TutorialState,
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
        // initial weather from a separate stream: world/pawn
        // generation streams stay byte-identical to before weather
        let weather = {
            let mut wr = Rng::new(seed ^ 0x5745_4154_4845_5201);
            roll_weather(&mut wr, "spring",
                         &Params::default().weather, 1050)
        };
        let mut sim = Sim {
            w, h, terrain, objects, zones, pawns: vec![], stock: BTreeMap::new(),
            registry: ActionRegistry::new(), tick: 1050, rng, log: vec![], events: vec![], auto_l2: true, relationships: Default::default(), commitments: vec![], locale: Locale::new("en"), decisions: vec![], items: vec![], blueprints: vec![], demolish_orders: vec![], designations: vec![], next_designation_id: 0, bills: vec![], next_bill_id: 0, next_item_id: 0, dirty_tiles: vec![], diff_event_cursor: 0, diff_decision_cursor: 0, params: Params::default(), has_terminal: false, terminals: vec![], research_points: 0.0, current_tech: None, unlocked_tech: Default::default(), object_state: Default::default(), resources: vec![], growing_crop: Default::default(), crops: vec![], power_stored: 50.0, power_gen: 0.0, power_use: 0.0, power_cap: 200.0, power_outage: false, power_solar: 0.0, power_wind: 0.0, power_wood: 0.0, ai_config: AiConfig::default(), ai_requests: vec![], ai_audit: vec![], next_ai_request_id: 0, ai_last_trigger: Default::default(), social_log: vec![], player_dialogue: vec![], player_commitments: vec![], next_dialogue_id: 0, incidents: vec![], next_incident_id: 0, room_map: vec![-1; (w*h) as usize], room_infos: vec![], rooms_dirty: true, save_settings: SaveSettings::default(), autosave_due: false, last_autosave_tick: 0, missions: vec![], next_mission_id: 0, leader_id: None, last_election_tick: 0, weather, animals: vec![], next_animal_id: 0, caravan: None, next_caravan_tick: 1050 + Params::default().trade.first_arrival_ticks, caravan_seq: 0, faction_demands: vec![], next_faction_demand_id: 0, last_faction_demand_tick: 0, leader_mode: "elected".into(), appointed_leader_id: None, remote_orders: vec![], next_remote_order_id: 0,
            expeditions: vec![], next_expedition_id: 0,
            maps: vec![MapSite { id: 0, name: "home".into(), seed,
                biome: "temperate".into(),
                known_resources: vec!["wood".into(), "food".into(),
                    "stone".into(), "raw_water".into()],
                status: "home".into() }],
            next_map_id: 1,
            next_event_tick: 1050 + Params::default().events
                .story_interval_ticks,
            event_seq: 0, last_leader_assignment_tick: 0,
            leader_assignment_history: vec![],
            world_seed: seed,
            hostiles: vec![], next_hostile_id: 0,
            next_raid_tick: 1050 + Params::default().combat
                .raid_interval_ticks.max(1),
            raid_seq: 0,
            tutorial: TutorialState::default(),
        };
        for a in core_actions() { sim.registry.register(a).unwrap(); }
        // starting camp: stockpile zone, beds, split work stations
        // (crafting bench + stove + research bench; the generic
        // workbench is buildable but no longer the starting bottleneck),
        // floor underneath (terrain: survives the furniture above it).
        for (x, y) in [(50, 50), (48, 48), (49, 48), (50, 48),
                       (51, 50), (52, 50), (52, 48), (53, 48), (53, 50)] {
            sim.set_terrain(x, y, Terrain::Floor);
        }
        sim.set_zone(50, 50, Some(ZoneKind::Stockpile));
        // starting camp sleeps in sleeping bags, not beds (Hu
        // 2026-12-29): low comfort, movable; beds are an upgrade
        // the player builds (cabin prefab has real beds).
        sim.set_object(48, 48, Some(ObjKind::SleepingBag));
        sim.set_object(49, 48, Some(ObjKind::SleepingBag));
        sim.set_object(50, 48, Some(ObjKind::SleepingBag));
        sim.set_object(51, 50, Some(ObjKind::Stove));
        sim.set_object(52, 50, Some(ObjKind::CraftingBench));
        sim.set_object(52, 48, Some(ObjKind::ResearchBench));
        // old-world basic power (Hu 2026-12-29): one salvaged solar
        // panel + one battery work before the related research;
        // research gates building MORE, not using these.
        sim.set_object(53, 48, Some(ObjKind::SolarPanel));
        sim.set_object(53, 50, Some(ObjKind::Battery));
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
        sim.spawn_initial_animals(seed);
        for (i, name) in ["Mei", "Jun", "Ada"].iter().enumerate() {
            sim.pawns.push(Pawn {
                id: i as u32, name: name.to_string(),
                x: 49 + i as i32, y: 49, hunger: 80.0, sleep: 90.0, belonging: 70.0, entertainment: 70.0, hygiene: 80.0, safety: 80.0, mood: 60.0,
                job: None, alive: true, attr: None, direction: None, knowledge: Default::default(), known_stock: Default::default(),
                work_priorities: default_work_priorities(), job_queue: vec![], schedule: default_schedule(), bed: None, outfit_policy: default_policy(), diet_policy: default_policy(), allowed_area: None, last_speech: None, last_topic: String::new(), last_chat_tick: 0, player_affection: 0.0, player_trust: 0.0, social_focus: None, focus_since: 0, last_focus_switch: 0, mood_sources: vec![], sleep_thought: None, social_status: 0.0, social_influence: 0.0, jealousy: 0.0, defiance: 0.0, faction: None, mission_thought: None, drafted: false, medical_policy: default_medical_policy(), move_acc: 0.0, conditions: vec![], clothing: None, prosthetics: vec![], away: false, expedition_id: None, leader_assignment: None, weapon: None, attack_target: None, next_attack_tick: 0,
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
            if matches!(self.objects[i], Some(ObjKind::Wall) | Some(ObjKind::Door))
                || matches!(k, Some(ObjKind::Wall) | Some(ObjKind::Door)) {
                self.rooms_dirty = true;
            }
            // any furniture change can change a room's purpose
            self.rooms_dirty = true;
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
            | "core:move_object" | "core:treat" | "core:tame")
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
        // ground/stockpile stacks + water tank contents: tank water
        // IS stock (production targets, known_stock, alerts, top bar
        // all read this one source)
        self.items.iter().filter(|s| s.item == k).map(|s| s.count).sum::<i64>()
            + self.tank_stored(k)
    }
    pub fn stock_map(&self) -> BTreeMap<String, i64> {
        let mut m = BTreeMap::new();
        for s in &self.items { *m.entry(s.item.clone()).or_insert(0) += s.count; }
        for (x, y) in self.tank_cells() {
            if let Some(st) = self.object_state_at(x, y) {
                if let Some(item) = &st.stored_item {
                    if st.stored_count > 0 {
                        *m.entry(item.clone()).or_insert(0) += st.stored_count;
                    }
                }
            }
        }
        m
    }
    fn deduct(&mut self, item: &str, mut n: i64) {
        // water is drawn from tanks first (drink/wash/purify input),
        // then loose stacks; other items only exist as stacks
        if item == "raw_water" || item == "clean_water" {
            let mut used_cells = vec![];
            for (x, y) in self.tank_cells() {
                if n <= 0 { break; }
                if let Some(st) = self.object_state
                    .get_mut(&format!("{x},{y}")) {
                    if st.stored_item.as_deref() == Some(item)
                        && st.stored_count > 0 {
                        let take = st.stored_count.min(n);
                        st.stored_count -= take; n -= take;
                        if take > 0 { used_cells.push((x, y)); }
                        if st.stored_count <= 0 {
                            st.stored_count = 0;
                            st.stored_item = None; // empty: type unlocks
                        }
                    }
                }
            }
            for (x, y) in used_cells { self.use_object(x, y); }
        }
        for s in &mut self.items {
            if s.item == item && n > 0 {
                let take = s.count.min(n); s.count -= take; n -= take;
            }
        }
        self.items.retain(|s| s.count > 0);
    }
    // ---------- water tanks (ONI reservoir, Hu 2026-12-29) ----------
    pub fn tank_cells(&self) -> Vec<(i32, i32)> {
        let mut out = vec![];
        for y in 0..self.h { for x in 0..self.w {
            if self.object_at(x, y) == Some(ObjKind::WaterTank) {
                out.push((x, y));
            }
        }}
        out
    }
    pub fn tank_capacity(&self) -> i64 {
        self.params.water.tank_capacity.max(1)
    }
    /// Total colony tank capacity (tanks x per-tank capacity).
    pub fn tank_capacity_total(&self) -> i64 {
        self.tank_cells().len() as i64 * self.tank_capacity()
    }
    pub fn tank_stored(&self, item: &str) -> i64 {
        self.tank_cells().iter()
            .filter_map(|&(x, y)| self.object_state_at(x, y))
            .filter(|st| st.stored_item.as_deref() == Some(item))
            .map(|st| st.stored_count.max(0)).sum()
    }
    /// Free space that would accept this fluid (same-type tanks +
    /// empty tanks; a raw tank never accepts clean and vice versa).
    pub fn tank_space_for(&self, item: &str) -> i64 {
        self.tank_cells().iter()
            .filter_map(|&(x, y)| self.object_state_at(x, y))
            .filter(|st| st.stored_item.as_deref()
                .map_or(true, |k| k == item))
            .map(|st| (self.tank_capacity()
                - st.stored_count.max(0)).max(0)).sum()
    }
    /// Nearest tank accepting this fluid (same-type first, then
    /// empty -- keeps one fluid consolidated instead of splitting).
    pub fn nearest_tank_for(&self, item: &str, from: (i32, i32))
        -> Option<(i32, i32)> {
        let mut best: Option<(u8, i32, i32, i32)> = None;
        for (x, y) in self.tank_cells() {
            let Some(st) = self.object_state_at(x, y) else { continue };
            let rank = match st.stored_item.as_deref() {
                Some(k) if k == item => 0,
                None => 1,
                _ => continue,
            };
            if st.stored_count >= self.tank_capacity() { continue; }
            let d = (x - from.0).abs() + (y - from.1).abs();
            if best.map_or(true, |(br, bd, _, _)| (rank, d) < (br, bd)) {
                best = Some((rank, d, x, y));
            }
        }
        best.map(|(_, _, x, y)| (x, y))
    }
    /// Deposit water into tanks (same-type first). Returns the
    /// leftover that did not fit (caller drops it at the stockpile).
    pub fn deposit_water(&mut self, item: &str, mut count: i64,
                         from: (i32, i32)) -> i64 {
        if item != "raw_water" && item != "clean_water" { return count; }
        while count > 0 {
            let Some((x, y)) = self.nearest_tank_for(item, from)
                else { break };
            let cap = self.tank_capacity();
            let put = {
                let st = self.object_state
                    .entry(format!("{x},{y}"))
                    .or_insert_with(|| ObjectState::for_kind(
                        ObjKind::WaterTank,
                        self.params.objects.berry_charges));
                let put = count.min(
                    (cap - st.stored_count.max(0)).max(0));
                if put > 0 {
                    st.stored_item = Some(item.to_string());
                    st.stored_count += put;
                }
                put
            };
            if put <= 0 { break; }
            count -= put;
            self.use_object(x, y);
        }
        count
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
        // drink / wash draw from a clean-water tank when one holds
        // water (deduct() already prefers tanks); else stockpile
        if (action_id == "core:drink_water" || action_id == "core:wash")
            && self.tank_stored("clean_water") > 0 {
            let mut best: Option<(i32, i32, i32)> = None;
            for (x, y) in self.tank_cells() {
                let holds = self.object_state_at(x, y).map_or(false, |st|
                    st.stored_item.as_deref() == Some("clean_water")
                    && st.stored_count > 0);
                if !holds { continue; }
                let d = (x - from.0).abs() + (y - from.1).abs();
                if best.map_or(true, |(bd, _, _)| d < bd) {
                    best = Some((d, x, y));
                }
            }
            if let Some((_, x, y)) = best { return Some((x, y)); }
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
                    // real bed beats sleeping bag regardless of dist
                    Some(ObjKind::SleepingBag) if station == "bed" => 1,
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
        // Draft / medical policy are player commands recorded in
        // the command log as intents, so replay reproduces them.
        if intent.action_id == "core:draft" {
            return self.set_drafted(intent.pawn_id,
                intent.params["drafted"].as_bool().unwrap_or(true));
        }
        if intent.action_id == "core:medical_policy" {
            return self.set_medical_policy(intent.pawn_id,
                intent.params["policy"].as_str().unwrap_or(""));
        }
        // goto is logged by order_goto; replay must accept it
        if intent.action_id == "core:goto" {
            return self.order_goto(intent.pawn_id,
                intent.params["x"].as_i64().unwrap_or(-1) as i32,
                intent.params["y"].as_i64().unwrap_or(-1) as i32);
        }
        // Drafted pawns take only direct player orders: L2/L3
        // autonomous intents are refused until undrafted.
        if intent.source != "player"
            && self.pawns.iter().any(|p| p.id == intent.pawn_id
                                     && p.drafted) {
            return Err("pawn is drafted".into());
        }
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
                "core:sleep" => matches!(self.object_at(x, y), Some(ObjKind::Bed) | Some(ObjKind::SleepingBag))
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
                matches!(self.object_at(bx, by),
                    Some(ObjKind::Bed) | Some(ObjKind::SleepingBag))
                && !self.target_claimed(bx, by, intent.pawn_id)) {
            self.pawns[pi].bed.unwrap() // assigned bed first (Assign)
        } else if intent.action_id == "core:sleep" {
            // no bed or sleeping bag: sleep on the ground where
            // you stand (RW), lowest comfort + outdoor thought
            self.find_station(&def.station, from, intent.pawn_id,
                &intent.action_id).unwrap_or(from)
        } else {
            self.find_station(&def.station, from, intent.pawn_id, &intent.action_id)
                .ok_or_else(|| format!("no station for {}", def.station))?
        };
        if def.station == "stockpile"
            && self.zone_at(tx, ty) == Some(ZoneKind::Stockpile) {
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
        self.pawns[pi].job = Some(Job { action_id: def.id.clone(), tx, ty, work_left: work_ticks, stack_id: None, blueprint_id: None, bill_id: None, carrying: eat_item.map(|i| (i, 1)), carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0, target_id: None });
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
            drafted: self.pawns[pi].drafted,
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
    /// Contract snapshot block: kind / temperature_c /
    /// precipitation / wind_speed. temperature_c is the outdoor
    /// temperature (seasonal + day/night + weather delta).
    pub fn weather_snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "kind": self.weather.kind,
            "temperature_c": self.outdoor_temp(),
            "precipitation": self.weather.precipitation
                .clamp(0.0, 1.0),
            "wind_speed": self.weather.wind_speed,
        })
    }
    pub fn weather_temp_delta(&self) -> f32 {
        let p = &self.params.weather;
        match self.weather.kind.as_str() {
            "rain" => p.rain_temp_delta,
            "snow" => p.snow_temp_delta,
            "wind" => p.wind_temp_delta,
            _ => p.clear_temp_delta,
        }
    }
    /// Outdoor movement multiplier; indoors weather does not slow
    /// anyone. Rain/snow/wind factors are params.weather.
    pub fn weather_move_factor_at(&self, x: i32, y: i32) -> f32 {
        if self.is_indoor(x, y) { return 1.0; }
        let p = &self.params.weather;
        match self.weather.kind.as_str() {
            "rain" => p.rain_move_factor,
            "snow" => p.snow_move_factor,
            "wind" => p.wind_move_factor,
            _ => 1.0,
        }.clamp(0.05, 2.0)
    }
    /// Outdoor mood source value for current weather (0 = clear).
    pub fn weather_mood(&self) -> f32 {
        let p = &self.params.weather;
        match self.weather.kind.as_str() {
            "rain" => p.rain_mood, "snow" => p.snow_mood,
            "wind" => p.wind_mood, _ => 0.0,
        }
    }
    pub fn weather_crop_factor(&self) -> f32 {
        let p = &self.params.weather;
        match self.weather.kind.as_str() {
            "rain" => p.rain_crop_growth_factor,
            "snow" => p.snow_crop_growth_factor,
            "wind" => p.wind_crop_growth_factor,
            _ => 1.0,
        }.max(0.0)
    }
    pub fn weather_fire_spread_factor(&self) -> f32 {
        let p = &self.params.weather;
        match self.weather.kind.as_str() {
            "rain" => p.rain_fire_spread_factor,
            "snow" => p.snow_fire_spread_factor,
            "wind" => p.wind_fire_spread_factor,
            _ => 1.0,
        }.max(0.0)
    }
    /// Re-roll weather for the current season from the saved RNG
    /// stream; a kind change is an event (client banner/log).
    pub fn reroll_weather(&mut self) {
        let previous = self.weather.kind.clone();
        let mut rng = Rng(self.weather.rng_state);
        // an old save / default state has rng_state 0: reseed the
        // stream from the tick so it is still deterministic
        if self.weather.rng_state == 0 {
            rng = Rng::new(0x5745_4154_4845_5201 ^ self.tick);
        }
        let season = self.season().to_string();
        self.weather = roll_weather(&mut rng, &season,
                                    &self.params.weather.clone(),
                                    self.tick);
        if self.weather.kind != previous {
            let kind = self.weather.kind.clone();
            self.emit("weather_changed", None,
                      &[("weather", kind),
                        ("previous_weather", previous)]);
        }
    }
    fn tick_weather(&mut self) {
        if self.tick >= self.weather.next_change_tick {
            self.reroll_weather();
        }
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
            "fresh" => &["meal", "food", "egg", "milk", "meat",
                         "potato", "rice"],
            "preserved" => &["preserved_food", "cheese"],
            "vegetarian" => &["meal", "egg", "milk", "cheese",
                              "potato", "rice"],
            _ => &["meal", "preserved_food", "cheese", "food",
                   "egg", "milk", "meat", "potato", "rice"],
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
                + self.stock_of("meal") + self.stock_of("egg")
                + self.stock_of("milk") + self.stock_of("meat")
                + self.stock_of("cheese") <= 0
            || Self::pawn_max_severity(p) >= 0.3
    }
    fn utility_choice_ex(&self, p: &Pawn)
        -> Option<(String, bool, Option<(i32, i32)>)> {
        // drafted: no autonomous work/social/sleep, whatever the
        // schedule or needs say (player orders only)
        if p.drafted || p.away { return None; }
        if p.sleep < self.sleep_threshold_for(p) {
            return Some(("core:sleep".into(), false, None)); }
        if p.hunger < self.params.thresholds.hunger_eat
            && self.edible_stock(p) > 0 {
            return Some(("core:eat".into(), false, None)); }
        // medical bed rest outranks direction/discretionary work
        if self.needs_bed_rest(p) {
            return Some(("core:sleep".into(), false, None)); }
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
        // Foreman assignment (組長主動分工): accepted assignment
        // outranks discretionary work, below survival/direction.
        if let Some(a) = &p.leader_assignment {
            if a.status == "accepted"
                && self.tick < a.expires_tick
                && action_work_group(&a.action_id)
                    .map_or(true, |g| p.work_priority(g) > 0) {
                return Some((a.action_id.clone(), false, None));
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
            .filter(|(_, p)| p.alive && !p.away && !p.drafted && p.job.is_none()
                && !self.needs_bed_rest(p)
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
                carrying_state: None, phase: 0, work_acc: 0.0, target_id: None });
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
                    phase: 0, work_acc: 0.0, target_id: None });
                continue;
            }
            let Some(pi) = self.idle_worker_for_target(Some("construction"), Some((bp.x, bp.y)), None)
                else { break };
            let ready = bp.needs.iter()
                .all(|(k, v)| bp.delivered.get(k).copied().unwrap_or(0) >= *v);
            if ready && self.blueprint_cell_blocked(bp.x, bp.y) {
                // clear resources first (chop/gather/mine/haul);
                // construction never makes them vanish
                self.designate_clearing(bp.x, bp.y);
                // depleted berry bush: gathered out, now clear it
                if self.object_at(bp.x, bp.y)
                    == Some(ObjKind::BerryBush)
                    && self.object_state_at(bp.x, bp.y)
                        .map_or(true, |st| st.quantity <= 0) {
                    self.set_object(bp.x, bp.y, None);
                }
                continue;
            }
            if ready {
                self.pawns[pi].job = Some(Job { action_id: "core:build_blueprint".into(),
                    tx: bp.x, ty: bp.y, work_left: bp.work_left,
                    stack_id: None, blueprint_id: Some(bp.id), bill_id: None, carrying: None, carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0, target_id: None });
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
                        carrying: None, carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0, target_id: None });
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
                phase: 0, work_acc: 0.0, target_id: None });
        }
        // haul loose items: water to tanks first, rest to stockpile;
        // every idle pawn, not one per tick. No stockpile and no
        // accepting tank = hauling paused (zone_alerts warns).
        loop {
            let Some(stack) = self.loose_stack().cloned() else { break };
            if let Some(pi) = self.idle_worker_for_target(Some("hauling"), Some((stack.x, stack.y)), None) {
                let pid = self.pawns[pi].id;
                if let Some(st) = self.items.iter_mut().find(|s| s.id == stack.id) { st.reserved_by = Some(pid); }
                self.pawns[pi].job = Some(Job { action_id: "core:haul".into(),
                    tx: stack.x, ty: stack.y, work_left: 0,
                    stack_id: Some(stack.id), blueprint_id: None, bill_id: None, carrying: None, carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0, target_id: None });
            } else { break; }
        }
    }

    // ---------- incidents: fire + tank breakage ----------
    /// Fault probability for one use of an object: grows with
    /// uses since maintenance, capped (Hu 2026-12-29: 每次使用
    /// 累積機率，定期維修降機率).
    pub fn fault_probability(&self, x: i32, y: i32) -> f32 {
        let Some(kind) = self.object_at(x, y) else { return 0.0 };
        let e = &self.params.events;
        let (base, per) = if kind == ObjKind::WaterTank
            || Self::is_power_equipment(kind) {
            (e.tank_break_base_prob, e.tank_break_prob_per_use)
        } else if Self::is_flammable(kind)
            || is_station_kind(kind) {
            (e.fire_base_prob, e.fire_prob_per_use)
        } else { return 0.0 };
        let uses = self.object_state_at(x, y)
            .map(|st| st.uses_since_maintenance).unwrap_or(0);
        (base + per * uses as f32).min(e.fault_prob_cap)
    }
    pub fn is_flammable(kind: ObjKind) -> bool {
        matches!(kind, ObjKind::Tree | ObjKind::Bed
            | ObjKind::SleepingBag | ObjKind::Table
            | ObjKind::Chair | ObjKind::Lamp | ObjKind::Heater
            | ObjKind::Door | ObjKind::Workbench
            | ObjKind::ResearchBench | ObjKind::Stove
            | ObjKind::CraftingBench | ObjKind::BerryBush
            | ObjKind::WoodGenerator)
    }
    pub fn is_power_equipment(kind: ObjKind) -> bool {
        matches!(kind, ObjKind::SolarPanel | ObjKind::WindTurbine
            | ObjKind::WoodGenerator | ObjKind::Battery
            | ObjKind::Relay | ObjKind::Terminal
            | ObjKind::Sprinkler)
    }
    pub fn break_equipment(&mut self, x: i32, y: i32) -> bool {
        let Some(kind) = self.object_at(x, y) else { return false };
        if !Self::is_power_equipment(kind) { return false; }
        if let Some(st) = self.object_state.get_mut(&format!("{x},{y}")) {
            if st.broken { return false; }
            st.broken = true;
        } else { return false; }
        self.start_incident("equipment_break", x, y);
        true
    }
    fn start_incident(&mut self, kind: &str, x: i32, y: i32) {
        if self.incidents.iter().any(|i| i.status == "active"
            && i.kind == kind && i.x == x && i.y == y) { return; }
        let id = self.next_incident_id;
        self.next_incident_id += 1;
        self.incidents.push(Incident { id, kind: kind.into(),
            x, y, started_tick: self.tick,
            status: "active".into(), resolved_tick: None,
            name: String::new(), expires_tick: None,
            detail: String::new(), preview: None });
        self.emit(&format!("incident_{kind}"), None,
            &[("x", x.to_string()), ("y", y.to_string())]);
    }
    fn resolve_incident(&mut self, kind: &str, x: i32, y: i32) {
        for inc in &mut self.incidents {
            if inc.status == "active" && inc.kind == kind
                && inc.x == x && inc.y == y {
                inc.status = "resolved".into();
                inc.resolved_tick = Some(self.tick);
            }
        }
        self.emit(&format!("incident_{kind}_resolved"), None,
            &[("x", x.to_string()), ("y", y.to_string())]);
    }
    pub fn ignite(&mut self, x: i32, y: i32) -> bool {
        let Some(kind) = self.object_at(x, y) else { return false };
        if !Self::is_flammable(kind)
            && !(kind == ObjKind::Wall && self.object_state_at(x, y)
                .and_then(|st| st.material.as_deref())
                == Some("wood")) {
            return false;
        }
        if let Some(st) = self.object_state.get_mut(&format!("{x},{y}")) {
            if st.burning { return false; }
            st.burning = true;
        } else { return false; }
        self.start_incident("fire", x, y);
        true
    }
    pub fn break_tank(&mut self, x: i32, y: i32) -> bool {
        if self.object_at(x, y) != Some(ObjKind::WaterTank) {
            return false;
        }
        if let Some(st) = self.object_state.get_mut(&format!("{x},{y}")) {
            if st.broken { return false; }
            st.broken = true;
        } else { return false; }
        self.start_incident("tank_leak", x, y);
        true
    }
    /// Record one use of an object and roll its fault chance.
    /// Stove/heater/lamp/stations can catch fire; tanks can
    /// break and leak. Maintenance resets the accumulation.
    pub fn use_object(&mut self, x: i32, y: i32) {
        let Some(kind) = self.object_at(x, y) else { return };
        let prob = self.fault_probability(x, y);
        if let Some(st) = self.object_state.get_mut(&format!("{x},{y}")) {
            st.uses += 1;
            st.uses_since_maintenance += 1;
        }
        if prob <= 0.0 { return; }
        if (self.rng.below(10000) as f32) < prob * 10000.0 {
            if kind == ObjKind::WaterTank {
                self.break_tank(x, y);
            } else if Self::is_power_equipment(kind) {
                self.break_equipment(x, y);
            } else {
                self.ignite(x, y);
            }
        }
    }
    // ---------- physical power (Hu 2026-12-29) ----------
    pub fn object_operational(&self, x: i32, y: i32) -> bool {
        self.object_state_at(x, y)
            .map_or(true, |st| !st.broken && !st.burning)
    }
    pub fn power_counts(&self) -> (usize, usize, usize, usize) {
        let mut c = (0, 0, 0, 0);
        for y in 0..self.h { for x in 0..self.w {
            if !self.object_operational(x, y) { continue; }
            match self.object_at(x, y) {
                Some(ObjKind::SolarPanel) => c.0 += 1,
                Some(ObjKind::WindTurbine) => c.1 += 1,
                Some(ObjKind::WoodGenerator) => c.2 += 1,
                Some(ObjKind::Battery) => c.3 += 1,
                _ => {}
            }
        }}
        c
    }
    pub fn power_capacity(&self) -> f64 {
        self.power_counts().3 as f64
            * self.params.power.battery_capacity
    }
    pub fn object_power_output(&self, x: i32, y: i32) -> f64 {
        if !self.object_operational(x, y) { return 0.0; }
        let p = &self.params.power;
        match self.object_at(x, y) {
            Some(ObjKind::SolarPanel) =>
                p.solar_output * self.daylight(),
            // wind output follows the actual weather wind_speed:
            // calm clear days generate little, wind weather peaks
            Some(ObjKind::WindTurbine) => p.wind_output
                * ((self.weather.wind_speed as f64) / 10.0)
                    .clamp(0.05, 1.4),
            Some(ObjKind::WoodGenerator) => {
                if self.object_state_at(x, y)
                    .map_or(false, |st| st.fuel > 0.0) {
                    p.wood_generator_output
                } else { 0.0 }
            }
            _ => 0.0,
        }
    }
    pub fn object_power_use(&self, x: i32, y: i32) -> f64 {
        if !self.object_operational(x, y) { return 0.0; }
        let p = &self.params.power;
        match self.object_at(x, y) {
            Some(ObjKind::Terminal) => p.terminal_use,
            Some(ObjKind::Relay) => p.relay_use,
            Some(ObjKind::Lamp) => p.lamp_use,
            Some(ObjKind::Heater) => p.heater_use,
            Some(ObjKind::Sprinkler) => p.sprinkler_use,
            _ => 0.0,
        }
    }
    pub fn object_powered(&self, x: i32, y: i32) -> bool {
        self.object_operational(x, y) && !self.power_outage
    }
    /// Recompute generation/use/capacity from actual entities.
    /// With advance=true one tick of battery charge/discharge and
    /// wood-generator fuel burn/refuel is applied. No wiring grid:
    /// one colony pool (basic model); outage disables consumers.
    pub fn recompute_power(&mut self, advance: bool) {
        // refuel wood generators from real wood stock first
        if advance {
            let gens: Vec<(i32, i32)> = (0..self.h)
                .flat_map(|y| (0..self.w).map(move |x| (x, y)))
                .filter(|&(x, y)| self.object_at(x, y)
                    == Some(ObjKind::WoodGenerator)
                    && self.object_operational(x, y))
                .collect();
            for (x, y) in gens {
                let fuel = self.object_state_at(x, y)
                    .map(|st| st.fuel).unwrap_or(0.0);
                if fuel < 1.0 && self.stock_of("wood") > 0 {
                    self.deduct("wood", 1);
                    if let Some(st) = self.object_state
                        .get_mut(&format!("{x},{y}")) {
                        st.fuel += 1.0;
                    }
                }
            }
        }
        let (mut solar, mut wind, mut wood_gen, mut use_) =
            (0.0, 0.0, 0.0, 0.0);
        for y in 0..self.h { for x in 0..self.w {
            match self.object_at(x, y) {
                Some(ObjKind::SolarPanel) =>
                    solar += self.object_power_output(x, y),
                Some(ObjKind::WindTurbine) =>
                    wind += self.object_power_output(x, y),
                Some(ObjKind::WoodGenerator) =>
                    wood_gen += self.object_power_output(x, y),
                _ => {}
            }
            use_ += self.object_power_use(x, y);
        }}
        let robots = self.pawns.iter().filter(|p| p.alive
            && p.attr.as_ref().map(|a|
                a.species == Species::Robot).unwrap_or(false))
            .count() as f64;
        use_ += robots * self.params.power.robot_use;
        self.power_solar = solar;
        self.power_wind = wind;
        self.power_wood = wood_gen;
        self.power_gen = solar + wind + wood_gen;
        self.power_use = use_;
        self.power_cap = self.power_capacity();
        if advance {
            let net = self.power_gen - self.power_use;
            // stored energy covers a deficit for this tick only
            // if there is enough of it; otherwise outage
            self.power_outage = net < 0.0
                && self.power_stored + net * 0.01 < 0.0;
            self.power_stored = (self.power_stored + net * 0.01)
                .clamp(0.0, self.power_cap);
            // burn generator fuel while actually generating
            let burn = self.params.power.wood_per_tick;
            if burn > 0.0 {
                let gens: Vec<(i32, i32)> = (0..self.h)
                    .flat_map(|y| (0..self.w).map(move |x| (x, y)))
                    .filter(|&(x, y)| self.object_at(x, y)
                        == Some(ObjKind::WoodGenerator)
                        && self.object_power_output(x, y) > 0.0)
                    .collect();
                for (x, y) in gens {
                    if let Some(st) = self.object_state
                        .get_mut(&format!("{x},{y}")) {
                        st.fuel = (st.fuel - burn).max(0.0);
                    }
                }
            }
        } else {
            self.power_stored = self.power_stored
                .clamp(0.0, self.power_cap);
            self.power_outage = self.power_gen < self.power_use
                && self.power_stored <= 0.0;
        }
    }
    pub fn comm_device_at(&self, x: i32, y: i32)
        -> Option<&'static str> {
        if self.power_outage { return None; }
        let mut relay = false;
        for yy in 0..self.h { for xx in 0..self.w {
            if !self.object_operational(xx, yy) { continue; }
            let d = (x - xx).abs() + (y - yy).abs();
            match self.object_at(xx, yy) {
                Some(ObjKind::Terminal)
                    if d <= self.params.knowledge.terminal_radius =>
                    return Some("terminal"),
                Some(ObjKind::Relay)
                    if d <= self.params.power.relay_radius =>
                    relay = true,
                _ => {}
            }
        }}
        if relay { Some("relay") } else { None }
    }
    /// Per-tick incident simulation: fire damage/spread, tank
    /// leaks, heater/lamp use accumulation, and dispatching
    /// extinguish / repair / auto-maintenance work.
    pub fn tick_incidents(&mut self) {
        // powered devices + operating power equipment accumulate
        // use periodically (same fault system as fire/tanks)
        let interval = self.params.power.use_interval_ticks.max(1);
        if self.tick % interval == 0 && self.tick > 0 {
            let cells: Vec<(i32, i32)> = (0..self.h)
                .flat_map(|y| (0..self.w).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let Some(kind) = self.object_at(x, y) else {
                        return false };
                    if self.object_state_at(x, y).map_or(false,
                        |st| st.broken || st.burning) { return false; }
                    match kind {
                        ObjKind::Heater | ObjKind::Lamp
                        | ObjKind::Terminal | ObjKind::Relay
                        | ObjKind::Sprinkler =>
                            !self.power_outage,
                        ObjKind::SolarPanel =>
                            self.daylight() > 0.0,
                        ObjKind::WindTurbine | ObjKind::Battery =>
                            true,
                        ObjKind::WoodGenerator =>
                            self.object_state_at(x, y)
                                .map_or(false, |st| st.fuel > 0.0),
                        _ => false,
                    }
                }).collect();
            for (x, y) in cells { self.use_object(x, y); }
        }
        // fire damage + spread
        let burning: Vec<(i32, i32)> = self.object_state.iter()
            .filter(|(_, st)| st.burning)
            .filter_map(|(k, _)| {
                let mut it = k.split(',');
                Some((it.next()?.parse().ok()?,
                      it.next()?.parse().ok()?))
            }).collect();
        for (x, y) in &burning {
            let (x, y) = (*x, *y);
            let destroyed = if self.tick % 10 == 0 {
                if let Some(st) = self.object_state
                    .get_mut(&format!("{x},{y}")) {
                    st.durability -=
                        self.params.events.fire_damage_per_tick;
                    st.durability <= 0
                } else { false }
            } else { false };
            if destroyed {
                let kind = self.object_at(x, y);
                self.set_object(x, y, None);
                self.resolve_incident("fire", x, y);
                self.emit("object_burned_down", None,
                    &[("x", x.to_string()), ("y", y.to_string()),
                      ("structure", kind.map(kind_structure)
                          .unwrap_or("").into())]);
                continue;
            }
            if self.tick % self.params.events.fire_spread_interval
                    .max(1) == 0 {
                for (dx, dy) in [(1,0),(-1,0),(0,1),(0,-1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    // rain/snow suppress spread, wind fans it
                    if (self.rng.below(1000) as f32)
                        < self.params.events.fire_spread_prob
                            * self.weather_fire_spread_factor()
                            * 1000.0 {
                        self.ignite(nx, ny);
                    }
                }
            }
        }
        // tank leaks: stored water is lost until repaired
        if self.tick % self.params.events.tank_leak_interval.max(1)
            == 0 && self.tick > 0 {
            let leaking: Vec<(i32, i32)> = self.tank_cells()
                .into_iter().filter(|&(x, y)|
                    self.object_state_at(x, y)
                        .map_or(false, |st| st.broken
                            && st.stored_count > 0))
                .collect();
            for (x, y) in leaking {
                if let Some(st) = self.object_state
                    .get_mut(&format!("{x},{y}")) {
                    st.stored_count -= 1;
                    if st.stored_count <= 0 {
                        st.stored_count = 0;
                        st.stored_item = None;
                    }
                }
                self.emit("tank_leaked", None,
                    &[("x", x.to_string()), ("y", y.to_string())]);
            }
        }
        // dispatch: extinguish first, then repair broken, then
        // auto-maintenance for high-use objects
        let mut tasks: Vec<(&str, i32, i32, u32)> = vec![];
        for &(x, y) in &burning {
            if self.object_state_at(x, y)
                .map_or(false, |st| st.burning) {
                tasks.push(("core:extinguish", x, y,
                    self.params.events.extinguish_work));
            }
        }
        let broken_cells: Vec<(i32, i32)> = self.object_state.iter()
            .filter(|(_, st)| st.broken && !st.burning)
            .filter_map(|(k, _)| {
                let mut it = k.split(',');
                Some((it.next()?.parse().ok()?,
                      it.next()?.parse().ok()?))
            }).collect();
        for (x, y) in broken_cells {
            tasks.push(("core:repair_object", x, y,
                self.params.events.repair_work));
        }
        if self.params.events.auto_maintain_uses > 0 {
            let due: Vec<(i32, i32)> = self.object_state.iter()
                .filter(|(_, st)| !st.burning && !st.broken
                    && st.uses_since_maintenance
                        >= self.params.events.auto_maintain_uses)
                .filter_map(|(k, _)| {
                    let mut it = k.split(',');
                    Some((it.next()?.parse().ok()?,
                          it.next()?.parse().ok()?))
                }).filter(|&(x, y)| self.fault_probability(x, y) > 0.0)
                .collect();
            for (x, y) in due {
                tasks.push(("core:repair_object", x, y,
                    self.params.events.repair_work));
            }
        }
        for (action, x, y, work) in tasks {
            if self.target_claimed(x, y, u32::MAX) { continue; }
            let Some(pi) = self.idle_worker_for_target(
                Some("construction"), Some((x, y)), None)
                else { break };
            let pid = self.pawns[pi].id;
            self.pawns[pi].job = Some(Job {
                action_id: action.into(), tx: x, ty: y,
                work_left: work, stack_id: None, blueprint_id: None,
                bill_id: None, carrying: None,
                carrying_object: None, carrying_state: None,
                phase: 0, work_acc: 0.0, target_id: None });
            self.record_decision(pid, action, "incident");
        }
    }
    /// Sprinkler building (灑水建築): powered, unbroken sprinklers
    /// periodically wet dry crops in radius, consuming clean
    /// water (drinking reserve kept). Fault accumulation via
    /// use_object, same as other powered equipment.
    pub fn sprinkler_active(&self, x: i32, y: i32) -> bool {
        self.object_at(x, y) == Some(ObjKind::Sprinkler)
            && self.object_powered(x, y)
            && self.stock_of("clean_water")
                > self.params.agriculture
                    .irrigation_reserve_clean_water
            && self.crops.iter().any(|c| c.moisture < 0.6
                && (c.x - x).abs().max((c.y - y).abs())
                    <= self.params.agriculture.sprinkler_radius)
    }
    fn tick_sprinklers(&mut self) {
        let interval = self.params.agriculture
            .sprinkler_interval_ticks.max(1);
        if self.tick == 0 || self.tick % interval != 0 { return; }
        let cells: Vec<(i32, i32)> = (0..self.h)
            .flat_map(|y| (0..self.w).map(move |x| (x, y)))
            .filter(|&(x, y)| self.sprinkler_active(x, y)).collect();
        for (x, y) in cells {
            let cost = self.params.agriculture.sprinkler_water_cost;
            if self.stock_of("clean_water") <= self.params
                .agriculture.irrigation_reserve_clean_water + cost {
                break;
            }
            self.deduct("clean_water", cost);
            let r = self.params.agriculture.sprinkler_radius;
            let mut watered = 0;
            for c in &mut self.crops {
                if (c.x - x).abs().max((c.y - y).abs()) <= r
                    && c.moisture < 1.0 {
                    c.moisture = 1.0; watered += 1;
                }
            }
            self.use_object(x, y);
            self.emit("sprinkler_watered", None,
                &[("x", x.to_string()), ("y", y.to_string()),
                  ("count", watered.to_string())]);
        }
    }
    pub fn has_prosthetic(p: &Pawn, item: &str) -> bool {
        p.prosthetics.iter().any(|i| i == item)
    }
    fn complete_install_prosthetic(&mut self, pi: usize, job: &Job) {
        let Some(patient_id) = job.target_id else { return };
        let Some((item, _)) = job.carrying.clone() else { return };
        let doctor_id = self.pawns[pi].id;
        if let Some(p) = self.pawns.iter_mut()
            .find(|p| p.id == patient_id && p.alive) {
            if !p.prosthetics.contains(&item) {
                p.prosthetics.push(item.clone());
            }
            // surgery also stabilises the worst condition a little
            for c in &mut p.conditions {
                c.severity = (c.severity - 0.15).max(0.0);
                c.bleeding = 0.0;
            }
            p.conditions.retain(|c| c.severity > 0.02);
            p.mood = (p.mood + 3.0).min(100.0);
        }
        self.gain_skill_xp(pi, "medical",
            self.params.medical.install_work);
        self.emit("prosthetic_installed", Some(doctor_id),
            &[("patient", patient_id.to_string()),
              ("item", item)]);
    }
    /// Auto-dispatch installation when a prosthetic/implant is in
    /// stock and a settler can use it (injured first for limbs,
    /// researchers for implants). Medical policy "none" opts out.
    fn assign_prosthetics(&mut self) {
        for item in ["prosthetic_leg", "prosthetic_arm",
                     "neural_implant"] {
            if self.stock_of(item) <= 0 { continue; }
            let patient = self.pawns.iter()
                .filter(|p| p.alive && !p.away
                    && p.medical_policy != "none"
                    && !Self::has_prosthetic(p, item)
                    && !self.pawns.iter().any(|q| q.alive
                        && q.job.as_ref().map_or(false, |j|
                            j.action_id
                                == "core:install_prosthetic"
                            && j.target_id == Some(p.id))))
                .max_by(|a, b| {
                    let score = |p: &Pawn| {
                        Self::pawn_max_severity(p) * 100.0
                        + if item == "neural_implant" {
                            p.skill_level("research") as f32
                        } else { 0.0 } };
                    score(a).partial_cmp(&score(b))
                        .unwrap_or(std::cmp::Ordering::Equal) })
                .map(|p| (p.id, p.x, p.y));
            let Some((patient_id, px, py)) = patient else {
                continue };
            // limbs only auto-install on the injured; implants
            // are elective. Player command can force either.
            let sev = self.pawns.iter()
                .find(|p| p.id == patient_id)
                .map(|p| Self::pawn_max_severity(p))
                .unwrap_or(0.0);
            if item != "neural_implant" && sev < 0.25 { continue; }
            let doctor = self.pawns.iter().enumerate()
                .filter(|(_, p)| p.alive && !p.away && !p.drafted
                    && p.id != patient_id && p.job.is_none()
                    && p.work_priority("medical") > 0
                    && !self.needs_bed_rest(p)
                    && p.hunger >= self.params.thresholds.hunger_eat
                    && p.sleep >= self.sleep_threshold_for(p))
                .min_by_key(|(_, p)| (p.work_priority("medical"),
                    std::cmp::Reverse(p.skill_level("medical")),
                    p.id)).map(|(i, _)| i);
            let Some(pi) = doctor else { continue };
            self.deduct(item, 1);
            let pid = self.pawns[pi].id;
            self.pawns[pi].job = Some(Job {
                action_id: "core:install_prosthetic".into(),
                tx: px, ty: py,
                work_left: self.params.medical.install_work,
                stack_id: None, blueprint_id: None, bill_id: None,
                carrying: Some((item.into(), 1)),
                carrying_object: None, carrying_state: None,
                phase: 0, work_acc: 0.0,
                target_id: Some(patient_id) });
            self.record_decision(pid,
                "core:install_prosthetic", "medical");
        }
    }
    /// Mood = needs base + RW thought sources (Hu 2026-12-29):
    /// slept outdoors / own bed / sleeping bag / no dedicated bed,
    /// indoor comfort vs outdoor activity, temperature, room
    /// purpose, and resource crisis (no water / no food is NOT
    /// mood-neutral). Sources are stored for the inspector
    /// breakdown; crisis sources vanish when stock recovers.
    pub fn compute_mood(&self, pi: usize) -> (f32, Vec<(String, f32)>) {
        let p = &self.pawns[pi];
        let w = &self.params.mood_weights;
        let m = &self.params.mood;
        let base = p.hunger * w.hunger + p.sleep * w.sleep
            + p.belonging * w.belonging
            + p.entertainment * w.entertainment
            + p.hygiene * w.hygiene + p.safety * w.safety;
        let mut sources: Vec<(String, f32)> =
            vec![("mood.needs".into(), base)];
        let add = |sources: &mut Vec<(String, f32)>,
                       key: &str, v: f32| {
            if v != 0.0 { sources.push((key.into(), v)); }
        };
        // dedicated bed / sleeping bag / none (persistent thought)
        match p.bed {
            Some((bx, by)) => match self.object_at(bx, by) {
                Some(ObjKind::Bed) => {
                    add(&mut sources, "mood.own_bed", m.own_bed);
                    if self.room_at(bx, by).map_or(false, |r|
                        r.purpose == "bedroom" || r.purpose == "cabin") {
                        add(&mut sources, "mood.bedroom_room",
                            m.bedroom_room);
                    }
                }
                Some(ObjKind::SleepingBag) =>
                    add(&mut sources, "mood.own_sleeping_bag",
                        m.own_sleeping_bag),
                _ => add(&mut sources, "mood.no_dedicated_bed",
                         m.no_dedicated_bed),
            },
            None => add(&mut sources, "mood.no_dedicated_bed",
                        m.no_dedicated_bed),
        }
        // lingering sleep thought (outdoors etc.)
        if let Some((key, v, until)) = &p.sleep_thought {
            if self.tick < *until {
                add(&mut sources, key, *v);
            }
        }
        // indoor comfort / outdoor activity + temperature
        let indoor = self.is_indoor(p.x, p.y);
        let working = p.job.as_ref().map_or(false, |j|
            !matches!(j.action_id.as_str(),
                "core:sleep" | "core:socialize" | "core:relax"));
        if indoor {
            add(&mut sources, "mood.indoor_comfort", m.indoor_comfort);
            if let Some(r) = self.room_at(p.x, p.y) {
                if (r.purpose == "dining" || r.purpose == "cabin")
                    && p.job.as_ref().map_or(false, |j|
                        matches!(j.action_id.as_str(),
                            "core:eat" | "core:socialize"
                            | "core:relax")) {
                    add(&mut sources, "mood.room_purpose", 3.0);
                }
            }
        } else if !working {
            add(&mut sources, "mood.outdoor_activity",
                m.outdoor_activity);
        }
        if p.clothing.is_some() {
            add(&mut sources, "mood.clothing", 3.0);
        }
        let temp = self.temp_at(p.x, p.y);
        // clothing widens the cold side of the comfort range
        let comfort_min = self.params.indoor.comfort_min
            - if p.clothing.is_some() { 6.0 } else { 0.0 };
        if temp < comfort_min
            || temp > self.params.indoor.comfort_max {
            add(&mut sources, "mood.temp_discomfort",
                m.temp_discomfort);
        }
        // bad weather outdoors (rain/snow/wind) drags mood;
        // indoors it does not reach the pawn
        if !indoor {
            add(&mut sources, "mood.weather", self.weather_mood());
        }
        // resource crisis: sustained shortage drags mood down
        let pop = self.pawns.iter().filter(|q| q.alive).count()
            as i64;
        let clean = self.stock_of("clean_water");
        let food = self.stock_of("food")
            + self.stock_of("preserved_food")
            + self.stock_of("meal") + self.stock_of("egg")
            + self.stock_of("milk") + self.stock_of("meat")
            + self.stock_of("cheese");
        if clean <= 0 {
            add(&mut sources, "mood.water_shortage",
                m.water_shortage);
        } else if clean < pop {
            add(&mut sources, "mood.water_low", m.water_low);
        }
        if food <= 0 {
            add(&mut sources, "mood.food_shortage",
                m.food_shortage);
        } else if food < pop {
            add(&mut sources, "mood.food_low", m.food_low);
        }
        if clean <= 0 && food <= 0 {
            add(&mut sources, "mood.resource_crisis",
                m.resource_crisis);
        }
        let severity = Self::pawn_max_severity(p);
        if severity > 0.0 {
            add(&mut sources, "mood.pain",
                -severity * self.params.medical
                    .pain_mood_per_severity);
        }
        if let Some((key, v, until)) = &p.mission_thought {
            if self.tick < *until { add(&mut sources, key, *v); }
        }
        if p.social_status >= 10.0 {
            add(&mut sources, "mood.social_status",
                (p.social_status * 0.08).min(6.0));
        }
        if p.jealousy >= 10.0 {
            add(&mut sources, "mood.jealousy",
                -(p.jealousy * 0.08).min(8.0));
        }
        if self.incidents.iter().any(|inc| inc.status == "active"
            && inc.kind == "fire"
            && (inc.x - p.x).abs() + (inc.y - p.y).abs() <= 8) {
            add(&mut sources, "mood.fire_nearby", m.fire_nearby);
        }
        let mood = sources.iter().map(|(_, v)| v).sum::<f32>()
            .clamp(0.0, 100.0);
        (mood, sources)
    }
    pub fn step(&mut self) {
        self.tick_weather();
        self.ensure_rooms();
        self.tick_incidents();
        self.tick_sprinklers();
        self.tick_story_events();
        self.tick_expeditions();
        self.tick_combat();
        self.tick_leader_assignments();
        self.tick_medical();
        self.tick_animals();
        self.tick_trade();
        self.tick_faction_demands();
        self.update_missions();
        // crops grow by fertility x season (out of season = dormant)
        {
            let season = self.season().to_string();
            let tpd = self.params.daynight.ticks_per_day.max(1) as f32;
            let defs = crop_defs();
            let cells: Vec<(i32, i32, String)> = self.crops.iter()
                .map(|c| (c.x, c.y, c.crop.clone())).collect();
            for (i, (x, y, crop)) in cells.iter().enumerate() {
                // soil moisture: rain wets, time dries
                {
                    let a = &self.params.agriculture;
                    let mut m = self.crops[i].moisture
                        - a.moisture_decay_per_day / tpd;
                    if self.weather.kind == "rain" {
                        m += 1.2 / tpd;
                    }
                    self.crops[i].moisture = m.clamp(0.0, 1.0);
                }
                if let Some(def) = defs.iter().find(|d| &d.id == crop) {
                    if def.seasons.iter().any(|sn| sn == &season) {
                        // rain waters crops, snow stalls them;
                        // irrigated (wet) soil grows faster, dry
                        // soil slower (params.agriculture)
                        let a = &self.params.agriculture;
                        let moisture_f = a.dry_growth_factor
                            + self.crops[i].moisture
                            * (1.0 + a.irrigation_growth_bonus
                                - a.dry_growth_factor);
                        let rate = self.fertility_at(*x, *y)
                            * self.weather_crop_factor() * moisture_f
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
        self.assign_rescue(); // carry bed-rest patients to a bed
        self.assign_medical(); // doctors to untreated patients
        self.assign_prosthetics(); // 義肢/植入安裝
        self.assign_designations(); // colony-wide designations by Work priority
        self.assign_farming(); // sow / harvest growing zones
        self.assign_irrigation(); // water dry crops
        self.assign_logistics(); // deterministic logistics: runs in replay too
        self.ensure_blueprint_material_bills();
        self.ensure_water_chain(); // 缺淨水 -> 自動取水 + 淨化訂單
        self.ensure_animal_product_bills();
        self.equip_clothing();
        self.assign_bills(); // production queue (bills) at workbenches
        self.assign_animals(); // designated taming
        // L2 assigns jobs to idle pawns
        let idle: Vec<u32> = if self.auto_l2 { self.pawns.iter().filter(|p| p.alive && !p.away && !p.drafted && p.job.is_none()).map(|p| p.id).collect() } else { vec![] };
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
        // rescued patients are carried: their position follows
        // the rescuer until they are put in the bed
        {
            let carried: Vec<(u32, i32, i32)> = self.pawns.iter()
                .filter(|q| q.alive)
                .filter_map(|q| q.job.as_ref()
                    .filter(|j| j.action_id == "core:rescue"
                        && j.phase == 1)
                    .and_then(|j| j.target_id)
                    .map(|pid| (pid, q.x, q.y))).collect();
            for (pid, x, y) in carried {
                if let Some(pat) = self.pawns.iter_mut()
                    .find(|q| q.id == pid && q.alive) {
                    pat.x = x; pat.y = y;
                }
            }
        }
        // move / work
        for i in 0..self.pawns.len() {
            if !self.pawns[i].alive || self.pawns[i].away { continue; }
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
            let in_lan = self.comm_device_at(
                self.pawns[i].x, self.pawns[i].y).is_some();
            if near_stockpile || in_lan || !self.params.knowledge.stock_query_requires_terminal {
                self.pawns[i].known_stock = self.stock_map();
            }
            let (mood, sources) = self.compute_mood(i);
            let was_ok = self.pawns[i].mood >= self.params.thresholds.mood_critical;
            self.pawns[i].mood = mood;
            self.pawns[i].mood_sources = sources;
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
            // treat/tame targets move: follow patient/animal cell
            if let Some(j) = self.pawns[i].job.clone() {
                let follow = match j.action_id.as_str() {
                    "core:treat" | "core:install_prosthetic" =>
                        j.target_id.and_then(|id|
                        self.pawns.iter().find(|q| q.id == id
                            && q.alive && !q.conditions.is_empty())
                            .map(|q| (q.x, q.y))),
                    "core:tame" => j.target_id.and_then(|id|
                        self.animals.iter().find(|a| a.id == id
                            && !a.tamed).map(|a| (a.x, a.y))),
                    "core:hunt" => j.target_id.and_then(|id|
                        self.animals.iter().find(|a| a.id == id
                            && !a.tamed).map(|a| (a.x, a.y))),
                    "core:slaughter" => j.target_id.and_then(|id|
                        self.animals.iter().find(|a| a.id == id
                            && a.tamed).map(|a| (a.x, a.y))),
                    "core:rescue" if j.phase == 0 =>
                        j.target_id.and_then(|id|
                            self.pawns.iter().find(|q| q.id == id
                                && q.alive).map(|q| (q.x, q.y))),
                    _ => None,
                };
                if matches!(j.action_id.as_str(),
                            "core:treat" | "core:install_prosthetic" | "core:tame" | "core:hunt"
                            | "core:slaughter")
                    || (j.action_id == "core:rescue"
                        && j.phase == 0) {
                    match follow {
                        Some((fx, fy)) => {
                            let job = self.pawns[i].job.as_mut()
                                .unwrap();
                            job.tx = fx; job.ty = fy;
                        }
                        None => {
                            // patient recovered / animal gone:
                            // refund carried medicine/food
                            self.release_job_holds(i);
                            self.pawns[i].job = None;
                            continue;
                        }
                    }
                }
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
            // Weather movement: rain/snow/wind outdoors (and
            // species move_speed) scale cell steps via an
            // accumulator; clear weather + human speed = the old
            // one-cell-per-tick exactly. Work itself is not gated.
            let needs_move = dist > 1
                || (dist == 1 && self.walkable_at(job.tx, job.ty)
                    && (job.action_id == "core:goto"
                        || (job.action_id == "core:sleep"
                            && matches!(self.object_at(job.tx, job.ty),
                                Some(ObjKind::Bed)
                                | Some(ObjKind::SleepingBag)))));
            if needs_move {
                let speed = self.weather_move_factor_at(px, py)
                    * self.pawns[i].attr.as_ref()
                        .map(|a| a.move_speed).unwrap_or(1.0)
                    * if Self::has_prosthetic(&self.pawns[i],
                        "prosthetic_leg") {
                        1.0 + self.params.medical
                            .prosthetic_move_bonus } else { 1.0 }
                    * (1.0 - Self::pawn_max_severity(
                        &self.pawns[i]) * 0.5);
                self.pawns[i].move_acc += speed.max(0.05);
                if self.pawns[i].move_acc < 1.0 {
                    continue; // weather-slowed: no step this tick
                }
                self.pawns[i].move_acc =
                    (self.pawns[i].move_acc - 1.0).min(0.99);
            } else {
                self.pawns[i].move_acc = 0.0;
            }
            let onto_target = dist == 1 && self.walkable_at(job.tx, job.ty)
                && (job.action_id == "core:goto"
                    || (job.action_id == "core:sleep"
                        && matches!(self.object_at(job.tx, job.ty),
                            Some(ObjKind::Bed)
                            | Some(ObjKind::SleepingBag))));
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
                let speed = self.work_efficiency_at(job.tx, job.ty,
                        &job.action_id)
                    * self.leader_work_factor(i)
                    * if Self::has_prosthetic(&self.pawns[i],
                        "prosthetic_arm") {
                        1.0 + self.params.medical
                            .prosthetic_work_bonus } else { 1.0 }
                    * (1.0 - Self::pawn_max_severity(
                        &self.pawns[i]) * 0.4)
                    * match job.action_id.as_str() {
                    "core:build_blueprint" | "core:build_wall"
                    | "core:move_object" =>
                        0.5 + self.pawns[i].skill_level("construction") as f32 * 0.075,
                    // farming skill: sow/harvest speed (same curve)
                    "core:sow" | "core:harvest"
                    | "core:irrigate" =>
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
                    // comfort: bed > sleeping bag > ground (RW)
                    let comfort = match self.object_at(job.tx, job.ty) {
                        Some(ObjKind::Bed) =>
                            self.params.mood.bed_comfort,
                        Some(ObjKind::SleepingBag) =>
                            self.params.mood.sleeping_bag_comfort,
                        _ => self.params.mood.ground_comfort,
                    };
                    self.pawns[i].sleep = (self.pawns[i].sleep
                        + self.params.recovery.sleep_per_tick
                            * comfort).min(100.0);
                    // sleep thought: outdoors hurts, indoors helps
                    let (key, v) = if self.is_indoor(job.tx, job.ty) {
                        ("mood.slept_indoors",
                         self.params.mood.slept_indoors)
                    } else {
                        ("mood.slept_outdoors",
                         self.params.mood.slept_outdoors)
                    };
                    self.pawns[i].sleep_thought = Some((key.into(), v,
                        self.tick + self.params.mood.sleep_thought_ticks));
                }
            } else {
                self.complete_job(i, &job);
                if self.pawns[i].job.as_ref().map_or(false, |j| j.phase == 0) { self.pawns[i].job = None; }
            }
        }
        self.sweep_commitments();
        // social focus expiry: stale focus clears so the next
        // present pawn can become the focus
        for i in 0..self.pawns.len() {
            if self.pawns[i].social_focus.is_some()
                && self.tick.saturating_sub(self.pawns[i].focus_since)
                    > self.params.social.focus_expiry_ticks {
                self.pawns[i].social_focus = None;
            }
        }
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
        self.recompute_power(true);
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
        // daily / half-daily autosave due (host writes the slot)
        {
            let tpd = self.params.daynight.ticks_per_day.max(1);
            let period = match self.save_settings.autosave.as_str() {
                "daily" => Some(tpd),
                "half_daily" => Some((tpd / 2).max(1)),
                _ => None,
            };
            if let Some(period) = period {
                if self.tick > 0 && self.tick % period == 0
                    && self.last_autosave_tick != self.tick {
                    self.autosave_due = true;
                }
            }
        }
        {
            let tpd = self.params.daynight.ticks_per_day.max(1);
            if self.tick > 1050 && self.tick % tpd == 0 {
                self.decay_skill_xp_daily();
            }
        }
        self.tick_tutorial();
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
                        } else if self.items[pos].item == "raw_water"
                            || self.items[pos].item == "clean_water" {
                            // water prefers a tank; full / wrong-fluid
                            // tanks overflow to the stockpile
                            self.nearest_tank_for(&self.items[pos].item,
                                (self.items[pos].x, self.items[pos].y))
                            .or_else(|| self.nearest_stockpile(
                                (self.items[pos].x, self.items[pos].y)))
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
                    } else if (item == "raw_water" || item == "clean_water")
                        && self.object_at(job.tx, job.ty)
                            == Some(ObjKind::WaterTank) {
                        // arrived at a tank: fill it, overflow (tank
                        // filled meanwhile / fluid locked) goes to
                        // the nearest stockpile as item stacks
                        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
                        let leftover = self.deposit_water(item, *count, (px, py));
                        if leftover > 0 {
                            let (dx, dy) = self.nearest_stockpile((px, py))
                                .unwrap_or((px, py));
                            self.spawn_item(item, leftover, dx, dy);
                        }
                        self.emit("item_hauled", Some(self.pawns[pi].id),
                                  &[("item", item.clone()),
                                    ("count", (count - leftover).to_string()),
                                    ("to", "water_tank".into())]);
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
            let (bx, by) = (self.blueprints[bid].x, self.blueprints[bid].y);
            // safety net: resources are harvested, never vanish --
            // if the cell re-blocked, requeue + designate clearing
            if self.blueprint_cell_blocked(bx, by)
                && blueprint_layer(&self.blueprints[bid].structure)
                    != "zone" {
                self.blueprints[bid].work_left =
                    self.blueprints[bid].work_left.max(10);
                self.designate_clearing(bx, by);
                self.pawns[pi].job = None;
                return;
            }
            self.blueprints[bid].done = true;
            match self.blueprints[bid].structure.as_str() {
                "floor" => self.set_terrain(bx, by, Terrain::Floor),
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
            self.gain_skill_xp(pi, "construction",
                blueprint_work(&self.blueprints[bid].structure));
            self.emit("structure_completed", Some(self.pawns[pi].id),
                      &[("structure", self.blueprints[bid].structure.clone())]);
            self.record_mission_contribution(bid as u32,
                self.pawns[pi].id);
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
                        self.use_object(job.tx, job.ty);
                        self.gain_skill_xp(pi,
                            Self::skill_for_recipe(&bill.recipe_id),
                            recipe.work_ticks);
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
                // blueprint waiting on this cell: gathered out,
                // clear the bush so construction can proceed
                if self.object_state_at(job.tx, job.ty)
                        .map_or(false, |st| st.quantity <= 0)
                    && self.blueprints.iter().any(|b| !b.done
                        && b.x == job.tx && b.y == job.ty) {
                    self.set_object(job.tx, job.ty, None);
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
                        sown_tick: self.tick, moisture: 0.35 });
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
                        // demolishing a tank returns its water as
                        // stacks (never silently destroyed)
                        if kind == ObjKind::WaterTank {
                            if let Some(st) = self.object_state_at(job.tx, job.ty).cloned() {
                                if let Some(item) = st.stored_item {
                                    if st.stored_count > 0 {
                                        self.spawn_item(&item,
                                            st.stored_count, px, py);
                                    }
                                }
                            }
                        }
                        let fuel_left = self.object_state_at(
                            job.tx, job.ty).map(|st| st.fuel)
                            .unwrap_or(0.0);
                        self.set_object(job.tx, job.ty, None);
                        if fuel_left >= 1.0 {
                            self.spawn_item("wood",
                                fuel_left.floor() as i64, px, py);
                        }
                        if kind == ObjKind::Terminal {
                            self.terminals.retain(|t| *t != (job.tx, job.ty));
                            self.has_terminal = !self.terminals.is_empty();
                            self.spawn_item("parts", 1, px, py);
                        } else if matches!(kind,
                            ObjKind::SolarPanel | ObjKind::WindTurbine
                            | ObjKind::WoodGenerator | ObjKind::Battery
                            | ObjKind::Relay | ObjKind::Sprinkler) {
                            // half the parts/steel back
                            let cost = blueprint_cost(
                                kind_structure(kind), false);
                            for item in ["parts", "steel"] {
                                let refund = cost.get(item)
                                    .copied().unwrap_or(0) / 2;
                                if refund > 0 {
                                    self.spawn_item(item, refund,
                                        px, py);
                                }
                            }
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
                    Some("meal") => 75.0,
                    Some("preserved_food") => 65.0,
                    Some("cheese") => 60.0,
                    Some("meat") => 60.0,
                    Some("rice") => 50.0,
                    Some("egg") => 35.0,
                    Some("milk") => 30.0,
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
                self.research_points += (1.0 + skill as f64 * 0.15)
                    * if Self::has_prosthetic(&self.pawns[pi],
                        "neural_implant") {
                        1.0 + self.params.medical
                            .implant_research_bonus as f64
                    } else { 1.0 };
                self.use_object(job.tx, job.ty);
                self.check_tech_unlock();
            }
            "core:extinguish" => {
                if let Some(st) = self.object_state
                    .get_mut(&format!("{},{}", job.tx, job.ty)) {
                    st.burning = false;
                }
                self.resolve_incident("fire", job.tx, job.ty);
            }
            "core:repair_object" => {
                // maintenance/repair: fix breakage, reset fault
                // accumulation, restore some durability
                let was_broken = self.object_state_at(job.tx, job.ty)
                    .map_or(false, |st| st.broken);
                if let Some(st) = self.object_state
                    .get_mut(&format!("{},{}", job.tx, job.ty)) {
                    st.broken = false;
                    st.uses_since_maintenance = 0;
                    st.durability = (st.durability
                        + st.max_durability / 2).min(st.max_durability);
                }
                if was_broken {
                    self.resolve_incident("tank_leak", job.tx, job.ty);
                    self.resolve_incident("equipment_break",
                        job.tx, job.ty);
                    self.resolve_incident("equipment_failure",
                        job.tx, job.ty);
                }
                self.emit("object_maintained", Some(self.pawns[pi].id),
                    &[("x", job.tx.to_string()),
                      ("y", job.ty.to_string())]);
            }
            "core:build_wall" => self.set_wall(job.tx, job.ty, "wood"),
            "core:treat" => self.complete_treat(pi, job),
            "core:tame" => self.complete_tame(pi, job),
            "core:hunt" => self.complete_hunt(pi, job),
            "core:slaughter" => self.complete_slaughter(pi, job),
            "core:rescue" => self.complete_rescue(pi, job),
            "core:irrigate" => self.complete_irrigate(pi, job),
            "core:install_prosthetic" =>
                self.complete_install_prosthetic(pi, job),
            _ => {}
        }
        if let Some(a) = &mut self.pawns[pi].leader_assignment {
            if a.status == "accepted"
                && a.action_id == job.action_id {
                a.status = "completed".into();
            }
        }
        if !matches!(job.action_id.as_str(),
                     "core:treat" | "core:tame" | "core:hunt"
                     | "core:slaughter" | "core:rescue"
                     | "core:install_prosthetic") {
            if let Some(skill) = Self::skill_for_action(
                &job.action_id) {
                self.gain_skill_xp(pi, skill, def.work_ticks);
            }
        }
        // rare deterministic work accident on physical jobs
        if matches!(job.action_id.as_str(),
                "core:chop" | "core:mine" | "core:build_wall"
                | "core:demolish")
            && Self::det_frac(0xACC1, self.pawns[pi].id as u64,
                              self.tick)
                < self.params.medical.work_accident_chance {
            let pid = self.pawns[pi].id;
            self.inflict_condition(pid, "injury", 0.4,
                                   "work_accident");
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
    /// Set a pawn's social focus, respecting the switch cooldown
    /// (same focus always refreshes). Returns true if set.
    pub fn set_social_focus(&mut self, pi: usize, target: u32) -> bool {
        let p = &self.pawns[pi];
        if p.id == target { return false; }
        if p.social_focus == Some(target) {
            self.pawns[pi].focus_since = self.tick;
            return true;
        }
        if p.social_focus.is_some()
            && self.tick.saturating_sub(p.last_focus_switch)
                < self.params.social.focus_cooldown_ticks {
            return false; // cooldown: focus does not flicker
        }
        self.pawns[pi].social_focus = Some(target);
        self.pawns[pi].focus_since = self.tick;
        self.pawns[pi].last_focus_switch = self.tick;
        true
    }
    fn socialize_completed(&mut self, pi: usize) {
        if self.pawns[pi].drafted { return; }
        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
        let radius = self.params.needs.social_radius;
        // Listener must actually be present (Hu 2026-12-29
        // screenshot: AI talked to 老毛 who was not there). Prefer
        // the current social focus if present, else nearest pawn
        // inside the social radius. Nobody present = no line to a
        // person, no AI chat, small self belonging only.
        let focus = self.pawns[pi].social_focus;
        let present = |sim: &Self, j: usize| sim.pawns[j].alive
            && !sim.pawns[j].drafted
            && (sim.pawns[j].x - px).abs()
                + (sim.pawns[j].y - py).abs() <= radius;
        let listener = focus
            .and_then(|fid| (0..self.pawns.len())
                .find(|&j| j != pi && self.pawns[j].id == fid
                    && present(self, j)))
            .or_else(|| (0..self.pawns.len())
                .filter(|&j| j != pi && present(self, j))
                .min_by_key(|&j| (self.pawns[j].x - px).abs()
                    + (self.pawns[j].y - py).abs()));
        let Some(j) = listener else {
            self.pawns[pi].belonging = (self.pawns[pi].belonging
                + self.params.recovery.socialize_belonging * 0.25)
                .min(100.0);
            return;
        };
        let speaker_id = self.pawns[pi].id;
        let listener_id = self.pawns[j].id;
        self.set_social_focus(pi, listener_id);
        self.set_social_focus(j, speaker_id);
        self.pawns[pi].belonging = (self.pawns[pi].belonging
            + self.params.recovery.socialize_belonging).min(100.0);
        self.pawns[j].belonging = (self.pawns[j].belonging
            + self.params.recovery.socialize_other_belonging)
            .min(100.0);
        let topic = self.pick_social_topic(pi, Some(j));
        self.pawns[pi].knowledge.insert(topic.clone());
        self.pawns[j].knowledge.insert(topic.clone()); // gossip
        let line = self.template_line(pi, Some(j), &topic);
        self.record_speech(pi, Some(listener_id), &topic, line,
                           "template", "");
        let pid = speaker_id;
        self.emit("social_topic", Some(pid),
                  &[("topic", topic.clone()),
                    ("listener", listener_id.to_string())]);
        // Two-way (Hu: 對話對象要有反應，不是假互動): the listener
        // replies, relationships move both ways, and invitation
        // topics can become a real joint action + commitment.
        self.social_reply(pi, j, &topic);
        self.queue_ai_chat(pid, Some(listener_id), &topic);
    }

    /// Listener reaction: reply line (template; AI may word the
    /// speaker's line), relationship deltas, and -- for shortage
    /// topics -- an invitation the listener can accept, creating
    /// a commitment and actually sending both pawns to work.
    fn social_reply(&mut self, pi: usize, j: usize, topic: &str) {
        let speaker_id = self.pawns[pi].id;
        let listener_id = self.pawns[j].id;
        let zh = self.locale.lang.starts_with("zh");
        let invite_action: Option<&str> = match topic {
            "topic.water_shortage" => Some("core:fetch_water"),
            "topic.food_shortage" => Some("core:gather"),
            "topic.wood_shortage" => Some("core:chop"),
            "topic.construction" => Some("core:build_blueprint"),
            _ => None,
        };
        // acceptance: relationship + mood - need strain
        let rel = self.rel(listener_id, speaker_id);
        let lp = &self.pawns[j];
        let score = 50.0 + rel.affection * 0.4 + rel.trust * 0.3
            + (lp.mood - 50.0) * 0.3
            - if lp.hunger < self.params.thresholds.hunger_eat
                || lp.sleep < self.params.thresholds.sleep_rest {
                35.0 } else { 0.0 };
        let accepted = invite_action.is_some() && score >= 40.0;
        let reply = if invite_action.is_some() {
            if accepted {
                if zh { "好，一起去。現在就走，別拖了。" }
                else { "Alright, let's go together. Now." }
            } else if zh { "我現在走不開，你先去，我隨後跟上。" }
            else { "I can't right now; you go first." }
        } else {
            match (topic, zh) {
                ("topic.tension", true) =>
                    "……我聽到了。我們慢慢把話說開。",
                ("topic.tension", false) =>
                    "...I hear you. Let's talk it through.",
                ("topic.friendship", true) => "有你這句話就夠了。",
                ("topic.friendship", false) =>
                    "That means a lot, truly.",
                ("topic.lonely", true) => "我在這裡，陪你。",
                ("topic.lonely", false) => "I'm here with you.",
                ("topic.tired", true) => "辛苦了，找時間歇一下。",
                ("topic.tired", false) =>
                    "Rough day. Rest when you can.",
                (_, true) => "嗯，我懂。我們一起撐過去。",
                (_, false) => "Yeah, I get it. We'll get through it.",
            }
        };
        self.record_speech(j, Some(speaker_id), topic,
                           reply.into(), "template", "");
        // relationship movement both directions (tension cools,
        // everything else warms slightly; accepted invite more)
        let (aff, trust, intim) = if topic == "topic.tension" {
            (-1.0, 0.5, 0.0)
        } else if accepted { (3.0, 2.0, 2.0) }
        else { (1.5, 1.0, 1.0) };
        for (a, b) in [(speaker_id, listener_id),
                       (listener_id, speaker_id)] {
            let r = self.rel_mut(a, b);
            r.affection = (r.affection + aff).clamp(-100.0, 100.0);
            r.trust = (r.trust + trust).clamp(-100.0, 100.0);
            r.intimacy = (r.intimacy + intim).clamp(-100.0, 100.0);
        }
        if let Some(action) = invite_action {
            if accepted {
                // commitment: listener promises the speaker, then
                // both actually go (idle pawns only; busy pawns
                // keep the commitment and direction chain picks
                // it up -- never yank a survival job)
                let _ = self.propose_commitment(listener_id,
                    speaker_id, action,
                    self.params.daynight.ticks_per_day / 2);
                self.emit("social_invite_accepted",
                    Some(listener_id),
                    &[("action", action.into()),
                      ("with", speaker_id.to_string())]);
                for pid in [listener_id, speaker_id] {
                    let idle = self.pawns.iter()
                        .any(|q| q.id == pid && q.alive
                            && q.job.is_none());
                    if idle && action != "core:build_blueprint" {
                        let _ = self.submit_intent(Intent {
                            pawn_id: pid,
                            action_id: action.into(),
                            params: serde_json::json!({}),
                            source: "l2".into() });
                    }
                }
            } else {
                self.emit("social_invite_declined",
                    Some(listener_id),
                    &[("action", action.into()),
                      ("with", speaker_id.to_string())]);
            }
        }
    }

    fn pick_social_topic(&mut self, pi: usize,
                         listener: Option<usize>) -> String {
        // survival anxiety dominates conversation when it happens
        if self.stock_of("clean_water") <= 0 {
            return "topic.water_shortage".into();
        }
        if self.total_edible_stock() <= 0 {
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
            mix(p.drafted as u8);
            if let Some(c) = &p.clothing {
                for b in c.bytes() { mix(b); }
            }
            for b in p.medical_policy.bytes() { mix(b); }
            for b in ((p.move_acc * 1000.0) as i64).to_le_bytes() {
                mix(b);
            }
            if let Some(w) = &p.weapon {
                for b in w.bytes() { mix(b); }
            }
            if let Some(t) = p.attack_target {
                for b in t.to_le_bytes() { mix(b); }
            }
            for b in p.next_attack_tick.to_le_bytes() { mix(b); }
        }
        for b in self.weather.kind.bytes() { mix(b); }
        for b in ((self.weather.precipitation * 1000.0) as i64)
            .to_le_bytes() { mix(b); }
        for b in ((self.weather.wind_speed * 1000.0) as i64)
            .to_le_bytes() { mix(b); }
        for b in self.weather.since_tick.to_le_bytes() { mix(b); }
        for b in self.weather.next_change_tick.to_le_bytes() {
            mix(b);
        }
        for b in self.weather.rng_state.to_le_bytes() { mix(b); }
        for d in &self.designations {
            for b in d.kind.bytes() { mix(b); }
            for b in d.x.to_le_bytes() { mix(b); }
            for b in d.y.to_le_bytes() { mix(b); }
        }
        // Canonical object state: hash every object cell with its
        // stored state or the kind default, ignoring stale entries.
        // Load normalises the map (fills defaults, drops stale), so
        // hashing the raw map made save/load hashes differ.
        for y in 0..self.h { for x in 0..self.w {
            let Some(kind) = self.object_at(x, y) else { continue };
            let owned;
            let st = match self.object_state_at(x, y) {
                Some(st) => st,
                None => { owned = ObjectState::for_kind(
                    kind, self.params.objects.berry_charges);
                    &owned }
            };
            for b in x.to_le_bytes() { mix(b); }
            for b in y.to_le_bytes() { mix(b); }
            for b in st.durability.to_le_bytes() { mix(b); }
            for b in st.quantity.to_le_bytes() { mix(b); }
            if let Some(m) = &st.material {
                for b in m.bytes() { mix(b); }
            }
            if let Some(m) = &st.stored_item {
                for b in m.bytes() { mix(b); }
            }
            for b in st.stored_count.to_le_bytes() { mix(b); }
            for b in st.uses.to_le_bytes() { mix(b); }
            for b in st.uses_since_maintenance.to_le_bytes() { mix(b); }
            for b in ((st.fuel * 1000.0) as i64).to_le_bytes() { mix(b); }
            mix(st.burning as u8); mix(st.broken as u8);
        }}
        for inc in &self.incidents {
            for b in inc.kind.bytes() { mix(b); }
            for b in inc.x.to_le_bytes() { mix(b); }
            for b in inc.y.to_le_bytes() { mix(b); }
            for b in inc.status.bytes() { mix(b); }
            if let Some(pv) = &inc.preview {
                for b in pv.name.bytes() { mix(b); }
                for b in pv.background.bytes() { mix(b); }
                for (k, v) in &pv.skills {
                    for b in k.bytes() { mix(b); }
                    mix(v.level); mix(v.passion);
                }
                for t in &pv.traits {
                    for b in t.bytes() { mix(b); }
                }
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
            for b in ((c.moisture * 10000.0) as i64)
                .to_le_bytes() { mix(b); }
        }
        for v in [self.power_stored, self.power_gen, self.power_use,
                  self.power_cap, self.power_solar, self.power_wind,
                  self.power_wood, self.research_points] {
            for b in ((v * 1000.0) as i64).to_le_bytes() { mix(b); }
        }
        mix(self.power_outage as u8);
        if let Some(t) = &self.current_tech {
            for b in t.bytes() { mix(b); }
        }
        for t in &self.unlocked_tech {
            for b in t.bytes() { mix(b); }
        }
        for p in &self.pawns {
            for v in [p.player_trust, p.player_affection,
                      p.social_status, p.social_influence,
                      p.jealousy, p.defiance] {
                for b in ((v * 100.0) as i64).to_le_bytes() { mix(b); }
            }
            if let Some(f) = &p.faction {
                for b in f.bytes() { mix(b); }
            }
        }
        for m in &self.missions {
            for b in m.id.to_le_bytes() { mix(b); }
            for b in m.kind.bytes() { mix(b); }
            for b in m.status.bytes() { mix(b); }
            for b in m.target_count.to_le_bytes() { mix(b); }
            for id in &m.blueprint_ids {
                for b in id.to_le_bytes() { mix(b); }
            }
        }
        if let Some(id) = self.leader_id {
            for b in id.to_le_bytes() { mix(b); }
        }
        for b in self.leader_mode.bytes() { mix(b); }
        if let Some(id) = self.appointed_leader_id {
            for b in id.to_le_bytes() { mix(b); }
        }
        for p in &self.pawns {
            for c in &p.conditions {
                for b in c.kind.bytes() { mix(b); }
                for b in c.body_part.bytes() { mix(b); }
                for b in ((c.severity * 10000.0) as i64)
                    .to_le_bytes() { mix(b); }
                for b in ((c.bleeding * 10000.0) as i64)
                    .to_le_bytes() { mix(b); }
                for b in ((c.immunity * 10000.0) as i64)
                    .to_le_bytes() { mix(b); }
            }
            if let Some(a) = &p.attr {
                for (k, v) in &a.skills {
                    for b in k.bytes() { mix(b); }
                    mix(v.level);
                    for b in ((v.xp * 100.0) as i64)
                        .to_le_bytes() { mix(b); }
                }
            }
        }
        for a in &self.animals {
            for b in a.id.to_le_bytes() { mix(b); }
            for b in a.species.bytes() { mix(b); }
            for b in a.x.to_le_bytes() { mix(b); }
            for b in a.y.to_le_bytes() { mix(b); }
            mix(a.tamed as u8);
            if let Some(o) = a.owner_id {
                for b in o.to_le_bytes() { mix(b); }
            }
            for b in ((a.tame_progress * 10000.0) as i64)
                .to_le_bytes() { mix(b); }
            for b in a.next_product_tick.to_le_bytes() { mix(b); }
            mix(a.hunt_designated as u8);
            mix(a.slaughter_designated as u8);
            for b in ((a.health * 100.0) as i64).to_le_bytes() {
                mix(b);
            }
        }
        for o in &self.remote_orders {
            for b in o.id.to_le_bytes() { mix(b); }
            for b in o.item.bytes() { mix(b); }
            for b in o.count.to_le_bytes() { mix(b); }
            for b in o.cost.to_le_bytes() { mix(b); }
            for b in o.eta_tick.to_le_bytes() { mix(b); }
            for b in o.status.bytes() { mix(b); }
        }
        for b in self.next_remote_order_id.to_le_bytes() {
            mix(b);
        }
        for p in &self.pawns {
            mix(p.away as u8);
            for i in &p.prosthetics {
                for b in i.bytes() { mix(b); }
            }
            if let Some(a) = &p.leader_assignment {
                for b in a.action_id.bytes() { mix(b); }
                for b in a.status.bytes() { mix(b); }
                for b in a.expires_tick.to_le_bytes() { mix(b); }
            }
        }
        for e in &self.expeditions {
            for b in e.id.to_le_bytes() { mix(b); }
            for b in e.status.bytes() { mix(b); }
            for b in e.eta_tick.to_le_bytes() { mix(b); }
            for b in e.seed.to_le_bytes() { mix(b); }
            for b in e.depart_tick.to_le_bytes() { mix(b); }
            for b in e.biome.bytes() { mix(b); }
            if let Some(t) = e.recall_tick {
                for b in t.to_le_bytes() { mix(b); }
            }
            for b in ((e.recall_progress * 10000.0) as i64)
                .to_le_bytes() { mix(b); }
            for id in &e.member_ids {
                for b in id.to_le_bytes() { mix(b); }
            }
        }
        for m in &self.maps {
            for b in m.id.to_le_bytes() { mix(b); }
            for b in m.status.bytes() { mix(b); }
            for b in m.seed.to_le_bytes() { mix(b); }
        }
        for b in self.next_event_tick.to_le_bytes() { mix(b); }
        for b in self.event_seq.to_le_bytes() { mix(b); }
        for b in self.next_caravan_tick.to_le_bytes() { mix(b); }
        for b in self.caravan_seq.to_le_bytes() { mix(b); }
        if let Some(c) = &self.caravan {
            for b in c.id.to_le_bytes() { mix(b); }
            for b in c.leaves_tick.to_le_bytes() { mix(b); }
            for (k, v) in &c.stock {
                for b in k.bytes() { mix(b); }
                for b in v.to_le_bytes() { mix(b); }
            }
        }
        for d in &self.faction_demands {
            for b in d.id.to_le_bytes() { mix(b); }
            for b in d.faction.bytes() { mix(b); }
            for b in d.kind.bytes() { mix(b); }
            for b in d.status.bytes() { mix(b); }
            for b in d.deadline_tick.to_le_bytes() { mix(b); }
        }
        for b in self.world_seed.to_le_bytes() { mix(b); }
        for hst in &self.hostiles {
            for b in hst.id.to_le_bytes() { mix(b); }
            for b in hst.kind.bytes() { mix(b); }
            for b in hst.x.to_le_bytes() { mix(b); }
            for b in hst.y.to_le_bytes() { mix(b); }
            for b in ((hst.health * 100.0) as i64)
                .to_le_bytes() { mix(b); }
            if let Some(r) = hst.raid_id {
                for b in r.to_le_bytes() { mix(b); }
            }
            for b in hst.next_attack_tick.to_le_bytes() {
                mix(b);
            }
            for b in hst.last_move_tick.to_le_bytes() { mix(b); }
        }
        for b in self.next_hostile_id.to_le_bytes() { mix(b); }
        for b in self.next_raid_tick.to_le_bytes() { mix(b); }
        for b in self.raid_seq.to_le_bytes() { mix(b); }
        for d in &self.tutorial.done { mix(*d as u8); }
        mix(self.tutorial.skipped as u8);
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
                "moisture": plant.map(|c| c.moisture),
                "irrigated": plant.map(|c| c.moisture >= 0.6),
            }));
        }
        out
    }

    // ---------- skills XP / medical / animals / trade / factions ----------
    /// Deterministic fraction from (salt, a, b): no RNG-stream
    /// consumption, so replay and save/load reproduce it exactly.
    pub fn det_frac(salt: u64, a: u64, b: u64) -> f32 {
        let mut z = salt ^ a.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ b.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % 10000) as f32 / 10000.0
    }
    pub fn skill_xp_needed(&self, level: u8) -> f32 {
        self.params.skills.xp_base_needed
            + level as f32 * self.params.skills.xp_needed_per_level
    }
    /// Gain XP for completed work. Passion multiplies gain
    /// (params.skills.passion_xp_multiplier); level caps at 20
    /// (ADR-26) and robot skill packs cap at 12.
    pub fn gain_skill_xp(&mut self, pi: usize, skill: &str,
                         work_ticks: u32) {
        if work_ticks == 0 || pi >= self.pawns.len() { return; }
        let cap = match self.pawns[pi].attr.as_ref().map(|a| a.species) {
            Some(Species::Robot) => 12, _ => 20 };
        let mut level_ups: Vec<u8> = vec![];
        if let Some(a) = &mut self.pawns[pi].attr {
            if let Some(sk) = a.skills.get_mut(skill) {
                if sk.level >= cap { sk.xp = 0.0; return; }
                let mult = self.params.skills.passion_xp_multiplier
                    [(sk.passion.min(2)) as usize];
                sk.xp += work_ticks as f32
                    * self.params.skills.xp_per_work_tick * mult;
                loop {
                    let need = self.params.skills.xp_base_needed
                        + sk.level as f32
                        * self.params.skills.xp_needed_per_level;
                    if sk.xp < need || sk.level >= cap { break; }
                    sk.xp -= need; sk.level += 1;
                    level_ups.push(sk.level);
                }
                if sk.level >= cap { sk.xp = 0.0; }
            }
        }
        let pid = self.pawns[pi].id;
        for level in level_ups {
            self.emit("skill_level_up", Some(pid),
                &[("skill", skill.to_string()),
                  ("level", level.to_string())]);
        }
    }
    pub fn skill_for_action(action_id: &str) -> Option<&'static str> {
        Some(match action_id {
            "core:chop" | "core:gather" | "core:mine"
            | "core:fetch_water" => "gathering",
            "core:sow" | "core:harvest" => "farming",
            "core:build_blueprint" | "core:build_wall"
            | "core:demolish" | "core:move_object"
            | "core:extinguish" => "construction",
            "core:repair_object" => "engineering",
            "core:research" => "research",
            "core:socialize" => "social",
            "core:treat" | "core:install_prosthetic" => "medical",
            "core:tame" => "social",
            "core:hunt" => "shooting",
            "core:slaughter" => "gathering",
            "core:rescue" => "medical",
            "core:irrigate" => "farming",
            _ if action_id.contains("purify_water")
                || action_id.contains("preserve_food") => "cooking",
            _ if action_id.contains("repair_machine") => "engineering",
            _ => return None,
        })
    }
    pub fn skill_for_recipe(recipe_id: &str) -> &'static str {
        match recipe_id {
            "purify_water" | "preserve_food" | "cook_meal"
            | "make_cheese" | "cook_potato_meal"
            | "cook_rice_meal" => "cooking",
            "repair_machine" => "engineering",
            _ => "crafting",
        }
    }
    fn decay_skill_xp_daily(&mut self) {
        let decay = self.params.skills.daily_xp_decay.clamp(0.0, 1.0);
        if decay <= 0.0 { return; }
        for p in &mut self.pawns {
            if let Some(a) = &mut p.attr {
                for sk in a.skills.values_mut() {
                    sk.xp *= 1.0 - decay;
                }
            }
        }
    }

    // ----- medical -----
    pub fn pawn_max_severity(p: &Pawn) -> f32 {
        p.conditions.iter().map(|c| c.severity).fold(0.0, f32::max)
    }
    pub fn needs_bed_rest(&self, p: &Pawn) -> bool {
        Self::pawn_max_severity(p)
            >= self.params.medical.bed_rest_severity
            || p.conditions.iter().any(|c| c.bleeding > 0.2)
    }
    /// Inflict/merge a condition (fire burns, work accidents,
    /// illness rolls, tests). Same kind merges by max severity.
    pub fn inflict_condition(&mut self, pawn_id: u32, kind: &str,
                             severity: f32, source: &str) {
        self.inflict_condition_part(pawn_id, kind, severity,
            source, "torso", false);
    }
    /// Body-part variant: conditions merge per (kind, body_part).
    /// accumulate=true (combat hits) adds severity + bleeding on
    /// every hit; false keeps the old max-severity merge (fire
    /// burns, illness, work accidents).
    pub fn inflict_condition_part(&mut self, pawn_id: u32,
                                  kind: &str, severity: f32,
                                  source: &str, body_part: &str,
                                  accumulate: bool) {
        let severity = if accumulate {
            severity.clamp(0.0, 1.0)
        } else { severity.clamp(0.05, 1.0) };
        let tick = self.tick;
        let bleeding_add = if kind == "injury" {
            severity * self.params.combat.bleeding_per_severity
        } else { 0.0 };
        let Some(p) = self.pawns.iter_mut()
            .find(|p| p.id == pawn_id && p.alive) else { return };
        let mut created = false;
        if let Some(c) = p.conditions.iter_mut()
            .find(|c| c.kind == kind
                && c.body_part == body_part) {
            if accumulate {
                c.severity = (c.severity + severity).min(1.0);
                c.bleeding = (c.bleeding + bleeding_add).min(1.0);
            } else {
                c.severity = c.severity.max(severity);
                c.bleeding = c.bleeding.max(
                    if kind == "injury" {
                        severity * 0.5 } else { 0.0 });
            }
            c.treated_quality = None;
            c.source = source.into();
        } else {
            created = true;
            p.conditions.push(HealthCondition {
                kind: kind.into(),
                body_part: body_part.into(),
                severity,
                bleeding: if kind == "injury" {
                    if accumulate { bleeding_add }
                    else { severity * 0.5 } } else { 0.0 },
                immunity: 0.0, treated_quality: None,
                since_tick: tick, source: source.into() });
        }
        if created || !accumulate {
            self.emit("condition_started", Some(pawn_id),
                &[("condition", kind.to_string()),
                  ("body_part", body_part.to_string()),
                  ("source", source.to_string())]);
        }
    }
    fn medicine_for_patient(&self, p: &Pawn) -> Option<&'static str> {
        match p.medical_policy.as_str() {
            "none" => None,
            "advanced" => ["advanced_medicine", "medicine", "herb"]
                .into_iter().find(|i| self.stock_of(i) > 0),
            _ => ["medicine", "herb"].into_iter()
                .find(|i| self.stock_of(i) > 0),
        }
    }
    /// Foreman effect: working near the elected/appointed leader
    /// is faster (coordination + obedience); the leader themself
    /// gets no bonus.
    pub fn leader_work_factor(&self, pi: usize) -> f32 {
        let Some(leader) = self.leader_id else { return 1.0 };
        if self.pawns[pi].id == leader { return 1.0; }
        let Some(l) = self.pawns.iter()
            .find(|q| q.id == leader && q.alive) else {
            return 1.0 };
        let p = &self.pawns[pi];
        if (p.x - l.x).abs() + (p.y - l.y).abs()
            <= self.params.social.leader_radius {
            1.0 + self.params.social.leader_work_bonus
        } else { 1.0 }
    }
    /// Downed: needs bed rest but is not in a bed / sleeping bag.
    pub fn needs_rescue(&self, p: &Pawn) -> bool {
        p.alive && !p.away && self.needs_bed_rest(p)
            && !matches!(self.object_at(p.x, p.y),
                Some(ObjKind::Bed) | Some(ObjKind::SleepingBag))
    }
    fn rescue_bed_for(&self, patient: &Pawn)
        -> Option<(i32, i32)> {
        if let Some((bx, by)) = patient.bed {
            if matches!(self.object_at(bx, by),
                Some(ObjKind::Bed) | Some(ObjKind::SleepingBag))
                && !self.target_claimed(bx, by, patient.id) {
                return Some((bx, by));
            }
        }
        self.find_station("bed", (patient.x, patient.y),
                          patient.id, "core:sleep")
    }
    /// Rescue dispatch: carry bed-rest patients who are not in a
    /// bed to their assigned / nearest free bed, before doctors
    /// treat them in the dirt. Patient stops other work.
    fn assign_rescue(&mut self) {
        let mut patients: Vec<u32> = self.pawns.iter()
            .filter(|p| self.needs_rescue(p)
                && !self.pawns.iter().any(|q| q.alive
                    && q.job.as_ref().map_or(false, |j|
                        j.action_id == "core:rescue"
                        && j.target_id == Some(p.id))))
            .map(|p| p.id).collect();
        patients.sort_by(|a, b| {
            let sev = |id: &u32| self.pawns.iter()
                .find(|p| p.id == *id)
                .map(|p| Self::pawn_max_severity(p))
                .unwrap_or(0.0);
            sev(b).partial_cmp(&sev(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for patient_id in patients {
            let Some(patient) = self.pawns.iter()
                .find(|p| p.id == patient_id).cloned()
                else { continue };
            if self.rescue_bed_for(&patient).is_none() {
                continue;
            }
            let rescuer = self.pawns.iter().enumerate()
                .filter(|(_, p)| p.alive && !p.away && !p.drafted
                    && p.id != patient_id && p.job.is_none()
                    && p.work_priority("medical") > 0
                    && !self.needs_bed_rest(p)
                    && p.hunger >= self.params.thresholds.hunger_eat
                    && p.sleep >= self.sleep_threshold_for(p)
                    && p.in_allowed_area(patient.x, patient.y))
                .min_by_key(|(_, p)| (p.work_priority("medical"),
                    std::cmp::Reverse(p.skill_level("medical")),
                    (p.x - patient.x).abs()
                        + (p.y - patient.y).abs(), p.id))
                .map(|(i, _)| i);
            let Some(pi) = rescuer else { continue };
            // patient waits to be carried, does not wander off
            if let Some(pat) = self.pawns.iter_mut()
                .find(|p| p.id == patient_id) {
                pat.job = None;
            }
            let pid = self.pawns[pi].id;
            self.pawns[pi].job = Some(Job {
                action_id: "core:rescue".into(),
                tx: patient.x, ty: patient.y,
                work_left: self.params.medical.rescue_work,
                stack_id: None, blueprint_id: None, bill_id: None,
                carrying: None, carrying_object: None,
                carrying_state: None, phase: 0, work_acc: 0.0,
                target_id: Some(patient_id) });
            self.record_decision(pid, "core:rescue", "medical");
        }
    }
    fn complete_rescue(&mut self, pi: usize, job: &Job) {
        let Some(patient_id) = job.target_id else { return };
        if job.phase == 0 {
            let Some(patient) = self.pawns.iter()
                .find(|p| p.id == patient_id && p.alive).cloned()
                else { return };
            let Some((bx, by)) = self.rescue_bed_for(&patient)
                else { return };
            if let Some(j) = self.pawns[pi].job.as_mut() {
                j.tx = bx; j.ty = by; j.phase = 1; j.work_left = 0;
            }
            return;
        }
        // put the patient in the bed; they rest there
        let (bx, by) = (job.tx, job.ty);
        let rescuer_id = self.pawns[pi].id;
        if let Some(pat) = self.pawns.iter_mut()
            .find(|p| p.id == patient_id && p.alive) {
            pat.x = bx; pat.y = by;
            pat.job = Some(Job {
                action_id: "core:sleep".into(), tx: bx, ty: by,
                work_left: 60, stack_id: None, blueprint_id: None,
                bill_id: None, carrying: None,
                carrying_object: None, carrying_state: None,
                phase: 0, work_acc: 0.0, target_id: None });
        }
        let rel = self.rel_mut(patient_id, rescuer_id);
        rel.trust = (rel.trust + 8.0).clamp(-100.0, 100.0);
        rel.affection = (rel.affection + 6.0).clamp(-100.0, 100.0);
        self.gain_skill_xp(pi, "medical",
            self.params.medical.rescue_work);
        // phase back to 0 so the complete_job caller clears
        // the job (phase 1 means "keep working" to the caller)
        if let Some(j) = self.pawns[pi].job.as_mut() {
            j.phase = 0;
        }
        self.emit("pawn_rescued", Some(rescuer_id),
            &[("patient", patient_id.to_string()),
              ("x", bx.to_string()), ("y", by.to_string())]);
    }
    /// Irrigation dispatch: dry crops get clean water carried
    /// from stock (reserve kept for drinking), one trip wets a
    /// radius of crops. Rain also wets soil (crop tick).
    fn assign_irrigation(&mut self) {
        let a = self.params.agriculture.clone();
        if self.stock_of("clean_water")
            <= a.irrigation_reserve_clean_water
                + a.irrigation_water_cost { return; }
        let mut dry: Vec<(i32, i32)> = self.crops.iter()
            .filter(|c| c.moisture < 0.35 && c.growth < 1.0)
            .map(|c| (c.x, c.y)).collect();
        dry.sort();
        for (x, y) in dry {
            if self.stock_of("clean_water")
                <= a.irrigation_reserve_clean_water
                    + a.irrigation_water_cost { break; }
            if self.target_claimed(x, y, u32::MAX) { continue; }
            // a nearby irrigator already covers this cell
            if self.pawns.iter().any(|q| q.alive
                && q.job.as_ref().map_or(false, |j|
                    j.action_id == "core:irrigate"
                    && (j.tx - x).abs() + (j.ty - y).abs()
                        <= a.irrigation_radius)) { continue; }
            let Some(pi) = self.idle_worker_for_target(
                Some("gathering"), Some((x, y)), Some("farming"))
                else { break };
            self.deduct("clean_water", a.irrigation_water_cost);
            let pid = self.pawns[pi].id;
            self.pawns[pi].job = Some(Job {
                action_id: "core:irrigate".into(), tx: x, ty: y,
                work_left: a.irrigation_work, stack_id: None,
                blueprint_id: None, bill_id: None,
                carrying: Some(("clean_water".into(),
                    a.irrigation_water_cost)),
                carrying_object: None, carrying_state: None,
                phase: 0, work_acc: 0.0, target_id: None });
            self.record_decision(pid, "core:irrigate",
                                 "designation");
        }
    }
    fn complete_irrigate(&mut self, pi: usize, job: &Job) {
        let radius = self.params.agriculture.irrigation_radius;
        let mut watered = 0;
        for c in &mut self.crops {
            if (c.x - job.tx).abs() + (c.y - job.ty).abs()
                <= radius {
                c.moisture = 1.0;
                watered += 1;
            }
        }
        self.emit("crop_irrigated", Some(self.pawns[pi].id),
            &[("count", watered.to_string()),
              ("x", job.tx.to_string()),
              ("y", job.ty.to_string())]);
    }
    /// Auto-dispatch doctors to the worst untreated patients.
    /// Medicine is deducted at dispatch and rides in job.carrying,
    /// so cancelling refunds it (release_job_holds).
    fn assign_medical(&mut self) {
        let mut patients: Vec<(u32, i32, i32, f32)> = self.pawns.iter()
            .filter(|p| p.alive && !p.away && !p.conditions.is_empty()
                && !self.pawns.iter().any(|q| q.alive
                    && q.job.as_ref().map_or(false, |j|
                        j.action_id == "core:rescue"
                        && j.target_id == Some(p.id)))
                && p.conditions.iter().any(|c|
                    c.treated_quality.is_none() || c.bleeding > 0.0))
            .map(|p| (p.id, p.x, p.y, Self::pawn_max_severity(p)))
            .collect();
        patients.sort_by(|a, b| b.3.partial_cmp(&a.3)
            .unwrap_or(std::cmp::Ordering::Equal));
        for (patient_id, px, py, _) in patients {
            if self.pawns.iter().any(|q| q.alive && q.job.as_ref()
                .map_or(false, |j| j.action_id == "core:treat"
                    && j.target_id == Some(patient_id))) { continue; }
            let doctor = self.pawns.iter().enumerate()
                .filter(|(_, p)| p.alive && !p.drafted
                    && p.id != patient_id && p.job.is_none()
                    && p.work_priority("medical") > 0
                    && !self.needs_bed_rest(p)
                    && p.hunger >= self.params.thresholds.hunger_eat
                    && p.sleep >= self.sleep_threshold_for(p)
                    && p.in_allowed_area(px, py))
                .min_by_key(|(_, p)| (p.work_priority("medical"),
                    std::cmp::Reverse(p.skill_level("medical")),
                    (p.x - px).abs() + (p.y - py).abs(), p.id))
                .map(|(i, _)| i);
            let Some(pi) = doctor else { continue };
            let medicine = self.pawns.iter()
                .find(|p| p.id == patient_id)
                .and_then(|p| self.medicine_for_patient(p));
            if let Some(item) = medicine { self.deduct(item, 1); }
            let pid = self.pawns[pi].id;
            self.pawns[pi].job = Some(Job {
                action_id: "core:treat".into(), tx: px, ty: py,
                work_left: self.params.medical.treat_work,
                stack_id: None, blueprint_id: None, bill_id: None,
                carrying: medicine.map(|i| (i.to_string(), 1)),
                carrying_object: None, carrying_state: None,
                phase: 0, work_acc: 0.0,
                target_id: Some(patient_id) });
            self.record_decision(pid, "core:treat", "medical");
        }
    }
    fn complete_treat(&mut self, pi: usize, job: &Job) {
        let Some(patient_id) = job.target_id else { return };
        let med_skill = self.pawns[pi].skill_level("medical") as f32;
        let med_bonus = match job.carrying.as_ref()
            .map(|(i, _)| i.as_str()) {
            Some("advanced_medicine") =>
                self.params.medical.advanced_quality_bonus,
            Some("medicine") =>
                self.params.medical.medicine_quality_bonus,
            Some("herb") => self.params.medical.herb_quality_bonus,
            _ => 0.0,
        };
        let quality = (0.25 + med_skill * 0.035 + med_bonus)
            .clamp(0.05, 1.0);
        let doctor_id = self.pawns[pi].id;
        let mut recovered = false;
        if let Some(p) = self.pawns.iter_mut()
            .find(|p| p.id == patient_id && p.alive) {
            for c in &mut p.conditions {
                c.severity = (c.severity
                    - (0.18 + quality * 0.42)).max(0.0);
                c.bleeding = 0.0;
                c.treated_quality = Some(quality);
                c.immunity = (c.immunity + quality * 0.4).min(1.0);
            }
            p.conditions.retain(|c| c.severity > 0.02);
            recovered = p.conditions.is_empty();
        }
        self.gain_skill_xp(pi, "medical",
            self.params.medical.treat_work);
        self.emit("condition_treated", Some(doctor_id),
            &[("patient", patient_id.to_string()),
              ("quality", format!("{quality:.2}"))]);
        if recovered {
            self.emit("condition_recovered", Some(patient_id), &[]);
        }
    }
    /// Condition progression/recovery, illness rolls, fire burns.
    fn tick_medical(&mut self) {
        let tpd = self.params.daynight.ticks_per_day.max(1) as f32;
        // daily illness roll (deterministic per pawn+day)
        if self.tick % (tpd as u64) == 0 && self.tick > 1050 {
            let day = self.tick / (tpd as u64);
            let ids: Vec<u32> = self.pawns.iter()
                .filter(|p| p.alive
                    && p.attr.as_ref().map_or(true, |a|
                        a.species == Species::Human))
                .map(|p| p.id).collect();
            for pid in ids {
                if Self::det_frac(0x11E55, pid as u64, day)
                    < self.params.medical.illness_daily_chance {
                    let sev = 0.25 + 0.4
                        * Self::det_frac(0x11E56, pid as u64, day);
                    self.inflict_condition(pid, "illness", sev,
                                           "illness");
                }
            }
        }
        // burns: standing next to a burning object
        let burning: Vec<(i32, i32)> = self.incidents.iter()
            .filter(|i| i.status == "active" && i.kind == "fire")
            .map(|i| (i.x, i.y)).collect();
        if !burning.is_empty() && self.tick % 150 == 0 {
            let victims: Vec<u32> = self.pawns.iter()
                .filter(|p| p.alive && burning.iter().any(|&(x, y)|
                    (p.x - x).abs() + (p.y - y).abs() <= 1))
                .map(|p| p.id).collect();
            for pid in victims {
                self.inflict_condition(pid, "burn", 0.35, "fire");
            }
        }
        let mut deaths: Vec<u32> = vec![];
        let mut recovered: Vec<u32> = vec![];
        for i in 0..self.pawns.len() {
            if !self.pawns[i].alive
                || self.pawns[i].conditions.is_empty() { continue; }
            let resting = self.pawns[i].job.as_ref().map_or(false, |j|
                j.action_id == "core:sleep")
                || matches!(self.object_at(self.pawns[i].x,
                    self.pawns[i].y),
                    Some(ObjKind::Bed) | Some(ObjKind::SleepingBag));
            let indoor = self.is_indoor(self.pawns[i].x,
                                         self.pawns[i].y);
            let hunger_f = if self.pawns[i].hunger >= 35.0 { 1.0 }
                else { 0.45 };
            for c in &mut self.pawns[i].conditions {
                let treated = c.treated_quality.unwrap_or(0.0);
                let mut rate = self.params.medical.recovery_per_day
                    * (0.35 + treated) * hunger_f / tpd;
                if resting {
                    rate *= self.params.medical
                        .bed_rest_recovery_multiplier;
                    if indoor { rate *= 1.25; }
                }
                if c.kind == "illness" {
                    c.immunity = (c.immunity + rate * 1.4).min(1.0);
                    if c.immunity < c.severity
                        && c.treated_quality.is_none() {
                        c.severity = (c.severity + self.params
                            .medical.untreated_worsen_per_day
                            / tpd).min(1.0);
                    } else {
                        c.severity = (c.severity - rate).max(0.0);
                    }
                } else if c.treated_quality.is_some() || resting {
                    c.severity = (c.severity - rate).max(0.0);
                } else {
                    // untreated injury/burn worsens slowly
                    c.severity = (c.severity + self.params.medical
                        .untreated_worsen_per_day / tpd).min(1.0);
                }
                if c.bleeding > 0.0 {
                    c.severity = (c.severity
                        + c.bleeding / tpd).min(1.0);
                }
            }
            let had = !self.pawns[i].conditions.is_empty();
            self.pawns[i].conditions.retain(|c| c.severity > 0.02);
            if had && self.pawns[i].conditions.is_empty() {
                recovered.push(self.pawns[i].id);
            }
            if Self::pawn_max_severity(&self.pawns[i]) >= 1.0 {
                deaths.push(self.pawns[i].id);
            }
        }
        for pid in recovered {
            self.emit("condition_recovered", Some(pid), &[]);
        }
        for pid in deaths {
            if let Some(p) = self.pawns.iter_mut()
                .find(|p| p.id == pid) {
                p.alive = false; p.job = None;
            }
            self.emit("pawn_died_medical", Some(pid), &[]);
        }
    }

    // ----- animals -----
    pub fn spawn_initial_animals(&mut self, seed: u64) {
        if !self.animals.is_empty() { return; }
        let mut ar = Rng::new(seed ^ 0xA11A_1A15);
        let plan: [(&str, usize); 5] = [("rabbit", 8),
            ("chicken", 6), ("fox", 4), ("deer", 4), ("goat", 4)];
        for (species, count) in plan {
            let mut placed = 0; let mut guard = 0;
            while placed < count && guard < 3000 {
                guard += 1;
                let x = 3 + ar.below(94) as i32;
                let y = 3 + ar.below(94) as i32;
                if (x - 50).abs() + (y - 50).abs() <= 6 { continue; }
                if !self.walkable_at(x, y) { continue; }
                if matches!(self.terrain_at(x, y),
                    Terrain::ShallowWater | Terrain::DeepWater) {
                    continue;
                }
                let id = self.next_animal_id;
                self.next_animal_id += 1;
                self.animals.push(Animal { id,
                    species: species.into(), x, y, health: 100.0,
                    hunger: 80.0, tamed: false, owner_id: None,
                    bond: 0.0, tame_progress: 0.0,
                    tame_designated: false,
                    hunt_designated: false,
                    slaughter_designated: false,
                    next_product_tick: self.tick
                        + self.params.animals.product_interval_ticks,
                    last_move_tick: self.tick });
                placed += 1;
            }
        }
    }
    fn tick_animals(&mut self) {
        let interval = self.params.animals.move_interval_ticks.max(1);
        let mut products: Vec<(String, i32, i32, u32)> = vec![];
        for ai in 0..self.animals.len() {
            let a = self.animals[ai].clone();
            // graze: hunger recovers on grass/dirt, decays elsewhere
            let graze = matches!(self.terrain_at(a.x, a.y),
                Terrain::Grass | Terrain::Dirt);
            {
                let an = &mut self.animals[ai];
                an.hunger = (an.hunger
                    + if graze { 0.004 } else { -0.006 })
                    .clamp(0.0, 100.0);
                if an.hunger <= 0.0 {
                    an.health = (an.health - 0.01).max(0.0);
                } else if an.health < 100.0 {
                    an.health = (an.health + 0.002).min(100.0);
                }
            }
            if a.tamed {
                if let Some(item) = animal_product(&a.species) {
                    if self.tick >= a.next_product_tick
                        && a.hunger > 25.0 {
                        products.push((item.into(), a.x, a.y, a.id));
                        self.animals[ai].next_product_tick = self.tick
                            + self.params.animals
                                .product_interval_ticks.max(1);
                    }
                }
                // pet belonging: tamed animal near its owner
                if let Some(owner) = a.owner_id {
                    if let Some(p) = self.pawns.iter_mut()
                        .find(|p| p.id == owner && p.alive
                            && (p.x - a.x).abs() + (p.y - a.y).abs()
                                <= self.params.animals.pet_radius) {
                        p.belonging = (p.belonging + self.params
                            .animals.pet_belonging_per_tick).min(100.0);
                    }
                }
            }
            if self.tick.saturating_sub(a.last_move_tick) < interval {
                continue;
            }
            self.animals[ai].last_move_tick = self.tick;
            // target: owner (pet) / camp (livestock) / wander (wild)
            let (tx, ty) = if a.tamed {
                match a.owner_id.and_then(|oid| self.pawns.iter()
                    .find(|p| p.id == oid && p.alive)
                    .map(|p| (p.x, p.y))) {
                    Some((ox, oy)) if matches!(a.species.as_str(),
                        "rabbit" | "fox") => (ox, oy),
                    _ => self.nearest_stockpile((a.x, a.y))
                        .unwrap_or((50, 50)),
                }
            } else { (a.x, a.y) };
            let dist = (tx - a.x).abs() + (ty - a.y).abs();
            let dir = if a.tamed && dist > 3 {
                // step toward target, deterministic tie-break
                if (tx - a.x).abs() >= (ty - a.y).abs() {
                    ((tx - a.x).signum(), 0)
                } else { (0, (ty - a.y).signum()) }
            } else {
                let r = Self::det_frac(0xA111A1, a.id as u64,
                                       self.tick / interval);
                match (r * 5.0) as i32 {
                    0 => (1, 0), 1 => (-1, 0), 2 => (0, 1),
                    3 => (0, -1), _ => (0, 0),
                }
            };
            let (nx, ny) = (a.x + dir.0, a.y + dir.1);
            if dir != (0, 0) && self.walkable_at(nx, ny)
                && !matches!(self.terrain_at(nx, ny),
                    Terrain::DeepWater) {
                self.animals[ai].x = nx;
                self.animals[ai].y = ny;
            }
        }
        self.animals.retain(|a| a.health > 0.0);
        for (item, x, y, aid) in products {
            self.spawn_item(&item, 1, x, y);
            self.emit("animal_product", None,
                &[("animal", aid.to_string()), ("item", item)]);
        }
    }
    fn assign_animals(&mut self) {
        let designated: Vec<Animal> = self.animals.iter()
            .filter(|a| a.tame_designated && !a.tamed)
            .cloned().collect();
        for a in designated {
            if self.pawns.iter().any(|q| q.alive && q.job.as_ref()
                .map_or(false, |j| j.action_id == "core:tame"
                    && j.target_id == Some(a.id))) { continue; }
            if self.stock_of("food") < self.params.animals
                .tame_food_cost { continue; }
            let Some(pi) = self.idle_worker_for_target(
                Some("animals"), Some((a.x, a.y)), Some("social"))
                else { continue };
            if self.needs_bed_rest(&self.pawns[pi]) { continue; }
            self.deduct("food", self.params.animals.tame_food_cost);
            let pid = self.pawns[pi].id;
            self.pawns[pi].job = Some(Job {
                action_id: "core:tame".into(), tx: a.x, ty: a.y,
                work_left: self.params.animals.tame_work,
                stack_id: None, blueprint_id: None, bill_id: None,
                carrying: Some(("food".into(),
                    self.params.animals.tame_food_cost)),
                carrying_object: None, carrying_state: None,
                phase: 0, work_acc: 0.0, target_id: Some(a.id) });
            self.record_decision(pid, "core:tame", "designation");
        }
        self.assign_hunt_slaughter();
    }
    fn assign_hunt_slaughter(&mut self) {
        let targets: Vec<Animal> = self.animals.iter()
            .filter(|a| (a.hunt_designated && !a.tamed)
                || (a.slaughter_designated && a.tamed))
            .cloned().collect();
        for a in targets {
            let action = if a.tamed { "core:slaughter" }
                else { "core:hunt" };
            if self.pawns.iter().any(|q| q.alive
                && q.job.as_ref().map_or(false, |j|
                    j.action_id == action
                    && j.target_id == Some(a.id))) { continue; }
            let skill = if a.tamed { "gathering" }
                else { "shooting" };
            let Some(pi) = self.idle_worker_for_target(
                Some("animals"), Some((a.x, a.y)), Some(skill))
                else { continue };
            if self.needs_bed_rest(&self.pawns[pi]) { continue; }
            let work = if a.tamed {
                self.params.animals.slaughter_work
            } else { self.params.animals.hunt_work };
            let pid = self.pawns[pi].id;
            self.pawns[pi].job = Some(Job {
                action_id: action.into(), tx: a.x, ty: a.y,
                work_left: work, stack_id: None,
                blueprint_id: None, bill_id: None, carrying: None,
                carrying_object: None, carrying_state: None,
                phase: 0, work_acc: 0.0, target_id: Some(a.id) });
            self.record_decision(pid, action, "designation");
        }
    }
    fn animal_killed(&mut self, pi: usize, aid: u32,
                     action: &str) {
        let Some(pos) = self.animals.iter()
            .position(|a| a.id == aid) else { return };
        let a = self.animals.remove(pos);
        let (meat, leather) = animal_yield(&a.species);
        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
        if meat > 0 { self.spawn_item("meat", meat, px, py); }
        if leather > 0 {
            self.spawn_item("leather", leather, px, py);
        }
        if a.species == "rabbit" && a.tamed {
            self.spawn_item("wool", 1, px, py);
        }
        // slaughtering a bonded pet grieves its owner
        if action == "core:slaughter" {
            if let Some(owner) = a.owner_id {
                if a.bond >= 0.5 {
                    if let Some(p) = self.pawns.iter_mut()
                        .find(|p| p.id == owner && p.alive) {
                        p.mission_thought = Some((
                            "mood.pet_slaughtered".into(), -10.0,
                            self.tick + 1800));
                    }
                }
            }
        }
        self.emit(if action == "core:hunt" { "animal_hunted" }
                  else { "animal_slaughtered" },
            Some(self.pawns[pi].id),
            &[("animal", aid.to_string()),
              ("species", a.species.clone()),
              ("meat", meat.to_string()),
              ("leather", leather.to_string())]);
    }
    fn complete_hunt(&mut self, pi: usize, job: &Job) {
        let Some(aid) = job.target_id else { return };
        let skill = self.pawns[pi].skill_level("shooting") as f32;
        let hit_chance = (self.params.animals
            .hunt_base_hit_chance + skill * 0.02).clamp(0.05, 0.98);
        let roll = Self::det_frac(0x4855_4E54, aid as u64, self.tick);
        let mut dead = false;
        let mut fled: Option<(i32, i32)> = None;
        if let Some(a) = self.animals.iter_mut()
            .find(|a| a.id == aid && !a.tamed) {
            if roll < hit_chance {
                a.health -= self.params.animals.hunt_base_damage
                    + skill * 3.0;
                dead = a.health <= 0.0;
            }
            if !dead {
                // wounded / missed animal flees from the hunter
                let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
                let dx = (a.x - px).signum();
                let dy = (a.y - py).signum();
                fled = Some((a.x + dx * 3, a.y + dy * 3));
            }
        } else { return; }
        self.gain_skill_xp(pi, "shooting",
            self.params.animals.hunt_work);
        if dead {
            self.animal_killed(pi, aid, "core:hunt");
            return;
        }
        if let Some((fx, fy)) = fled {
            if self.walkable_at(fx, fy) {
                if let Some(a) = self.animals.iter_mut()
                    .find(|a| a.id == aid) {
                    a.x = fx; a.y = fy;
                }
            }
        }
        // fox/deer may injure the hunter at close range
        let species = self.animals.iter().find(|a| a.id == aid)
            .map(|a| a.species.clone()).unwrap_or_default();
        if matches!(species.as_str(), "fox" | "deer")
            && Self::det_frac(0x4249_5445, aid as u64, self.tick) < 0.12 {
            let pid = self.pawns[pi].id;
            self.inflict_condition(pid, "injury", 0.3,
                                   "animal_attack");
        }
        // keep hunting: phase 1 keeps the job alive across the
        // complete_job caller clearing phase-0 jobs
        if let Some(j) = self.pawns[pi].job.as_mut() {
            j.phase = 1;
            j.work_left = self.params.animals.hunt_work;
        }
    }
    fn complete_slaughter(&mut self, pi: usize, job: &Job) {
        let Some(aid) = job.target_id else { return };
        if !self.animals.iter().any(|a| a.id == aid && a.tamed) {
            return;
        }
        self.gain_skill_xp(pi, "gathering",
            self.params.animals.slaughter_work);
        self.animal_killed(pi, aid, "core:slaughter");
    }
    fn complete_tame(&mut self, pi: usize, job: &Job) {
        let Some(aid) = job.target_id else { return };
        let skill = self.pawns[pi].skill_level("social") as f32;
        let handler = self.pawns[pi].id;
        let mut tamed_now = false;
        let mut species = String::new();
        if let Some(a) = self.animals.iter_mut().find(|a| a.id == aid) {
            species = a.species.clone();
            let gain = (0.34 + skill * 0.02)
                / animal_tame_difficulty(&a.species);
            a.tame_progress = (a.tame_progress + gain).min(1.0);
            a.bond = (a.bond + 0.25).min(1.0);
            if a.tame_progress >= 1.0 && !a.tamed {
                a.tamed = true;
                a.owner_id = Some(handler);
                a.tame_designated = false;
                a.next_product_tick = self.tick
                    + self.params.animals.product_interval_ticks;
                tamed_now = true;
            }
        }
        self.gain_skill_xp(pi, "social",
            self.params.animals.tame_work);
        self.emit(if tamed_now { "animal_tamed" }
                  else { "animal_tame_progress" },
            Some(handler),
            &[("animal", aid.to_string()), ("species", species)]);
    }
    pub fn apply_animal_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let aid = v["animal_id"].as_u64()
            .ok_or("animal_id required")? as u32;
        match v["op"].as_str().unwrap_or("") {
            "tame" | "designate_tame" => {
                let a = self.animals.iter_mut().find(|a| a.id == aid)
                    .ok_or_else(|| format!("no animal {aid}"))?;
                if a.tamed { return Err("already tamed".into()); }
                a.tame_designated = true;
                Ok(serde_json::json!({"animal_id": aid,
                    "designated": true,
                    "food_cost": self.params.animals.tame_food_cost,
                    "food_stock": self.stock_of("food")}))
            }
            "hunt" | "designate_hunt" => {
                let a = self.animals.iter_mut()
                    .find(|a| a.id == aid)
                    .ok_or_else(|| format!("no animal {aid}"))?;
                if a.tamed {
                    return Err("tamed animal: use slaughter".into());
                }
                a.hunt_designated = true;
                a.tame_designated = false;
                Ok(serde_json::json!({"animal_id": aid,
                    "hunt_designated": true}))
            }
            "cancel_hunt" => {
                let a = self.animals.iter_mut()
                    .find(|a| a.id == aid)
                    .ok_or_else(|| format!("no animal {aid}"))?;
                a.hunt_designated = false;
                Ok(serde_json::json!({"animal_id": aid}))
            }
            "slaughter" | "designate_slaughter" => {
                let a = self.animals.iter_mut()
                    .find(|a| a.id == aid)
                    .ok_or_else(|| format!("no animal {aid}"))?;
                if !a.tamed {
                    return Err("wild animal: use hunt".into());
                }
                a.slaughter_designated = true;
                Ok(serde_json::json!({"animal_id": aid,
                    "slaughter_designated": true}))
            }
            "cancel_slaughter" => {
                let a = self.animals.iter_mut()
                    .find(|a| a.id == aid)
                    .ok_or_else(|| format!("no animal {aid}"))?;
                a.slaughter_designated = false;
                Ok(serde_json::json!({"animal_id": aid}))
            }
            "cancel_tame" => {
                let a = self.animals.iter_mut().find(|a| a.id == aid)
                    .ok_or_else(|| format!("no animal {aid}"))?;
                a.tame_designated = false;
                Ok(serde_json::json!({"animal_id": aid}))
            }
            "assign_owner" | "set_owner" => {
                let owner = v["pawn_id"].as_u64()
                    .ok_or("pawn_id required")? as u32;
                if !self.pawns.iter().any(|p| p.id == owner && p.alive) {
                    return Err(format!("pawn {owner} not available"));
                }
                let a = self.animals.iter_mut().find(|a| a.id == aid)
                    .ok_or_else(|| format!("no animal {aid}"))?;
                if !a.tamed { return Err("animal not tamed".into()); }
                a.owner_id = Some(owner);
                Ok(serde_json::json!({"animal_id": aid,
                    "owner_id": owner}))
            }
            "release" => {
                let a = self.animals.iter_mut().find(|a| a.id == aid)
                    .ok_or_else(|| format!("no animal {aid}"))?;
                a.tamed = false; a.owner_id = None;
                a.tame_progress = 0.0; a.bond = 0.0;
                a.slaughter_designated = false;
                Ok(serde_json::json!({"animal_id": aid,
                    "released": true}))
            }
            op => Err(format!("unknown animal op {op}")),
        }
    }
    pub fn animals_snapshot(&self) -> serde_json::Value {
        serde_json::json!(self.animals.iter()
            .map(|a| serde_json::json!({
                "id": a.id, "species": a.species, "x": a.x, "y": a.y,
                "health": a.health, "hunger": a.hunger,
                "tamed": a.tamed, "owner_id": a.owner_id,
                "bond": a.bond, "tame_progress": a.tame_progress,
                "tame_designated": a.tame_designated,
                "hunt_designated": a.hunt_designated,
                "slaughter_designated": a.slaughter_designated,
                "meat_yield": animal_yield(&a.species).0,
                "leather_yield": animal_yield(&a.species).1,
                "pet": matches!(a.species.as_str(),
                                "rabbit" | "fox"),
                "product": animal_product(&a.species),
                "next_product_tick": a.next_product_tick,
            })).collect::<Vec<_>>())
    }

    // ----- trade caravan -----
    pub fn trade_base_price(item: &str) -> Option<f32> {
        Some(match item {
            "food" => 2.0, "preserved_food" => 4.0, "potato" => 2.0,
            "rice" => 3.0, "herb" => 3.0, "medicine" => 12.0,
            "advanced_medicine" => 25.0, "wood" => 1.0,
            "plank" => 2.0, "stone" => 2.0, "stone_block" => 4.0,
            "iron_ore" => 4.0, "gold_ore" => 15.0, "coal" => 3.0,
            "scrap_metal" => 3.0, "parts" => 8.0, "steel" => 10.0,
            "raw_water" => 1.0, "clean_water" => 2.0,
            "egg" => 3.0, "milk" => 4.0, "wool" => 5.0,
            "meal" => 8.0, "cheese" => 6.0, "meat" => 5.0,
            "prosthetic_arm" => 40.0, "prosthetic_leg" => 40.0,
            "neural_implant" => 80.0,
            "leather" => 6.0, "cloth" => 7.0, "clothing" => 18.0,
            "leather_clothing" => 20.0, "saw" => 15.0,
            "pot" => 12.0, "wrench" => 15.0,
            "standard_battery" => 1.0,
            _ => return None,
        })
    }
    pub fn spawn_caravan(&mut self) -> u32 {
        let seq = self.caravan_seq;
        self.caravan_seq += 1;
        let id = seq + 1;
        let names = ["河岸商隊", "舊世界行商", "北境駝隊", "電池商會"];
        let goods: [(&str, i64); 8] = [("food", 20), ("herb", 8),
            ("medicine", 4), ("parts", 6), ("steel", 4),
            ("preserved_food", 8), ("advanced_medicine", 2),
            ("clean_water", 12)];
        let mut stock = BTreeMap::new();
        let mut prices = BTreeMap::new();
        for (i, (item, n)) in goods.iter().enumerate() {
            stock.insert(item.to_string(), *n);
            let base = Self::trade_base_price(item).unwrap_or(1.0);
            let f = Self::det_frac(0x7ADE, seq as u64, i as u64);
            let fluct = self.params.trade.price_fluctuation;
            prices.insert(item.to_string(),
                (base * (1.0 - fluct + 2.0 * fluct * f)).max(0.5));
        }
        // sellable colony goods get prices too (same visit market)
        for item in ["wood", "plank", "stone", "stone_block",
                     "iron_ore", "gold_ore", "coal", "scrap_metal",
                     "potato", "rice", "egg", "milk", "wool",
                     "meal", "cheese", "meat", "leather", "cloth",
                     "clothing", "leather_clothing", "raw_water"] {
            let base = Self::trade_base_price(item).unwrap_or(1.0);
            let f = Self::det_frac(0x7ADF, seq as u64,
                                   item.len() as u64);
            let fluct = self.params.trade.price_fluctuation;
            prices.insert(item.to_string(),
                (base * (1.0 - fluct + 2.0 * fluct * f)).max(0.5));
        }
        self.caravan = Some(Caravan { id,
            name: names[(seq as usize) % names.len()].into(),
            x: 58, y: 54, arrived_tick: self.tick,
            leaves_tick: self.tick
                + self.params.trade.stay_ticks.max(1),
            stock, prices });
        self.emit("caravan_arrived", None,
            &[("caravan", id.to_string()),
              ("x", "58".into()), ("y", "54".into())]);
        id
    }
    /// Comms for remote ordering: a powered terminal or relay
    /// anywhere in the colony (relay = faster/cheaper delivery).
    pub fn remote_comm_kind(&self) -> Option<&'static str> {
        if self.power_outage { return None; }
        let mut terminal = false;
        for y in 0..self.h { for x in 0..self.w {
            if !self.object_operational(x, y) { continue; }
            match self.object_at(x, y) {
                Some(ObjKind::Relay) => return Some("relay"),
                Some(ObjKind::Terminal) => terminal = true,
                _ => {}
            }
        }}
        if terminal { Some("terminal") } else { None }
    }
    pub fn remote_price(&self, item: &str) -> Option<i64> {
        let base = Self::trade_base_price(item)?;
        if item == "standard_battery" { return None; }
        Some((base * self.params.trade.remote_markup)
            .ceil() as i64)
    }
    fn tick_trade(&mut self) {
        // remote-order deliveries land at the stockpile
        let due: Vec<RemoteOrder> = self.remote_orders.iter()
            .filter(|o| o.status == "pending"
                && self.tick >= o.eta_tick).cloned().collect();
        for order in due {
            if let Some(o) = self.remote_orders.iter_mut()
                .find(|o| o.id == order.id) {
                o.status = "delivered".into();
            }
            let (sx, sy) = self.nearest_stockpile((50, 50))
                .unwrap_or((50, 50));
            self.spawn_item(&order.item, order.count, sx, sy);
            self.emit("remote_order_delivered", None,
                &[("item", order.item.clone()),
                  ("count", order.count.to_string()),
                  ("order", order.id.to_string()),
                  ("x", sx.to_string()), ("y", sy.to_string())]);
        }
        if let Some(c) = &self.caravan {
            if self.tick >= c.leaves_tick {
                let id = c.id;
                self.caravan = None;
                self.next_caravan_tick = self.tick
                    + self.params.trade.interval_ticks.max(1);
                self.emit("caravan_departed", None,
                    &[("caravan", id.to_string())]);
            }
        } else if self.tick >= self.next_caravan_tick {
            self.spawn_caravan();
        }
    }
    pub fn apply_trade_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let op = v["op"].as_str().unwrap_or("");
        let item = v["item"].as_str().unwrap_or("").to_string();
        let count = v["count"].as_i64()
            .or_else(|| v["amount"].as_i64()).unwrap_or(1).max(1);
        if item == "standard_battery" {
            return Err("standard batteries are the currency".into());
        }
        // remote ordering over comms (no caravan needed)
        if op == "order" || op == "remote_order" {
            let kind = self.remote_comm_kind().ok_or(
                "remote ordering needs a powered terminal or relay (通訊)")?;
            let unit = self.remote_price(&item).ok_or_else(||
                format!("cannot remote-order {item}"))?;
            let relay = kind == "relay";
            let fee = ((self.params.trade.remote_fee as f32)
                * if relay { self.params.trade.relay_fee_factor }
                  else { 1.0 }).ceil() as i64;
            let cost = unit * count + fee;
            if self.stock_of("standard_battery") < cost {
                return Err(format!(
                    "need {cost} standard batteries"));
            }
            self.deduct("standard_battery", cost);
            let delivery = ((self.params.trade
                .remote_delivery_ticks as f32)
                * if relay {
                    self.params.trade.relay_delivery_factor
                  } else { 1.0 }) as u64;
            let id = self.next_remote_order_id;
            self.next_remote_order_id += 1;
            let eta = self.tick + delivery.max(1);
            self.remote_orders.push(RemoteOrder { id,
                item: item.clone(), count, cost, fee,
                placed_tick: self.tick, eta_tick: eta,
                status: "pending".into() });
            self.emit("remote_order_placed", None,
                &[("item", item.clone()),
                  ("count", count.to_string()),
                  ("cost", cost.to_string()),
                  ("eta_tick", eta.to_string()),
                  ("order", id.to_string())]);
            return Ok(serde_json::json!({"op": "order",
                "order_id": id, "item": item, "count": count,
                "cost_batteries": cost, "fee": fee,
                "eta_tick": eta, "comm_kind": kind,
                "batteries": self.stock_of("standard_battery")}));
        }
        if op == "cancel_order" {
            let oid = v["order_id"].as_u64()
                .or_else(|| v["id"].as_u64())
                .ok_or("order_id required")? as u32;
            let idx = self.remote_orders.iter().position(|o|
                o.id == oid && o.status == "pending")
                .ok_or_else(|| format!(
                    "no pending remote order {oid}"))?;
            let order = self.remote_orders[idx].clone();
            self.remote_orders[idx].status = "cancelled".into();
            // goods refunded, comm fee kept
            let refund = (order.cost - order.fee).max(0);
            let (sx, sy) = self.nearest_stockpile((50, 50))
                .unwrap_or((50, 50));
            if refund > 0 {
                self.spawn_item("standard_battery", refund, sx, sy);
            }
            self.emit("remote_order_cancelled", None,
                &[("item", order.item.clone()),
                  ("order", oid.to_string()),
                  ("refund", refund.to_string())]);
            return Ok(serde_json::json!({"op": "cancel_order",
                "order_id": oid, "refund_batteries": refund,
                "batteries": self.stock_of("standard_battery")}));
        }
        let Some(caravan) = self.caravan.clone() else {
            return Err("no caravan present".into()) };
        let price = caravan.prices.get(&item).copied()
            .ok_or_else(|| format!("caravan does not trade {item}"))?;
        match op {
            "buy" => {
                let have = caravan.stock.get(&item).copied()
                    .unwrap_or(0);
                if have < count {
                    return Err(format!(
                        "caravan stock {have} < {count}"));
                }
                let cost = (price * count as f32).ceil() as i64;
                if self.stock_of("standard_battery") < cost {
                    return Err(format!(
                        "need {cost} standard batteries"));
                }
                self.deduct("standard_battery", cost);
                if let Some(c) = &mut self.caravan {
                    *c.stock.entry(item.clone()).or_insert(0) -= count;
                }
                let (sx, sy) = self.nearest_stockpile(
                    (caravan.x, caravan.y)).unwrap_or((50, 50));
                self.spawn_item(&item, count, sx, sy);
                self.emit("trade_buy", None,
                    &[("item", item.clone()),
                      ("count", count.to_string()),
                      ("cost", cost.to_string())]);
                Ok(serde_json::json!({"op": "buy", "item": item,
                    "count": count, "cost_batteries": cost,
                    "batteries": self.stock_of("standard_battery"),
                    "batteries_left":
                        self.stock_of("standard_battery")}))
            }
            "sell" => {
                if self.stock_of(&item) < count {
                    return Err(format!("colony stock of {item} low"));
                }
                let gain = (price
                    * self.params.trade.sell_price_factor
                    * count as f32).round() as i64;
                if gain <= 0 {
                    return Err("lot too small to settle".into());
                }
                self.deduct(&item, count);
                if let Some(c) = &mut self.caravan {
                    *c.stock.entry(item.clone()).or_insert(0) += count;
                }
                let (sx, sy) = self.nearest_stockpile(
                    (caravan.x, caravan.y)).unwrap_or((50, 50));
                self.spawn_item("standard_battery", gain, sx, sy);
                self.emit("trade_sell", None,
                    &[("item", item.clone()),
                      ("count", count.to_string()),
                      ("gain", gain.to_string())]);
                Ok(serde_json::json!({"op": "sell", "item": item,
                    "count": count, "gain_batteries": gain,
                    "batteries":
                        self.stock_of("standard_battery")}))
            }
            _ => Err(format!("unknown trade op {op}")),
        }
    }
    pub fn trade_snapshot(&self) -> serde_json::Value {
        let remote_catalogue: Vec<serde_json::Value> =
            ["food", "preserved_food", "meal", "cheese", "egg",
             "milk", "wool", "cloth", "clothing", "herb",
             "medicine", "advanced_medicine", "parts", "steel",
             "plank", "clean_water", "saw", "pot", "wrench"]
            .iter().filter_map(|item| self.remote_price(item)
                .map(|price| serde_json::json!({
                    "item": item, "price": price })))
            .collect();
        serde_json::json!({
            "currency": "standard_battery",
            "batteries": self.stock_of("standard_battery"),
            "next_caravan_tick": if self.caravan.is_some() {
                serde_json::Value::Null
            } else { serde_json::json!(self.next_caravan_tick) },
            "next_arrival_tick": self.next_caravan_tick,
            "comm_available": self.remote_comm_kind().is_some(),
            "comm_kind": self.remote_comm_kind(),
            "remote_markup": self.params.trade.remote_markup,
            "remote_fee": self.params.trade.remote_fee,
            "remote_delivery_ticks":
                self.params.trade.remote_delivery_ticks,
            "remote_catalogue": remote_catalogue,
            "remote_orders": self.remote_orders.iter().rev()
                .take(12).map(|o| serde_json::json!({
                    "id": o.id, "item": o.item, "count": o.count,
                    "cost": o.cost, "fee": o.fee,
                    "placed_tick": o.placed_tick,
                    "eta_tick": o.eta_tick, "status": o.status }))
                .collect::<Vec<_>>(),
            "caravan": self.caravan.as_ref().map(|c| {
                serde_json::json!({
                    "id": c.id, "name": c.name, "x": c.x, "y": c.y,
                    "arrived_tick": c.arrived_tick,
                    "leaves_tick": c.leaves_tick,
                    "stock": c.stock,
                    "prices": c.prices.iter().map(|(k, v)| {
                        (k.clone(), serde_json::json!({
                            "buy": (v * 100.0).round() / 100.0,
                            "sell": ((v * self.params.trade
                                .sell_price_factor) * 100.0)
                                .round() / 100.0 }))
                    }).collect::<BTreeMap<_, _>>(),
                })
            }),
        })
    }

    // ----- faction demands -----
    fn faction_members(&self, faction: &str) -> Vec<u32> {
        self.pawns.iter()
            .filter(|p| p.alive
                && p.faction.as_deref() == Some(faction))
            .map(|p| p.id).collect()
    }
    /// All edible stock (any diet), for shortage checks.
    pub fn total_edible_stock(&self) -> i64 {
        ["meal", "preserved_food", "cheese", "food", "egg",
         "milk", "meat", "potato", "rice"].iter()
            .map(|i| self.stock_of(i)).sum()
    }
    fn demand_current_count(&self, kind: &str) -> i64 {
        match kind {
            "food_security" => self.total_edible_stock(),
            "water_security" => self.stock_of("clean_water"),
            "medical_care" => self.stock_of("medicine")
                + self.stock_of("advanced_medicine")
                + self.stock_of("herb"),
            _ => 0,
        }
    }
    /// Generate a demand when a faction is large and aggrieved
    /// (or forced, for tests). Kind follows the faction's actual
    /// grievance: sickness, shortages, exhaustion, recognition.
    pub fn maybe_generate_faction_demand(&mut self, force: bool)
        -> Option<u32> {
        if self.faction_demands.iter().any(|d|
            matches!(d.status.as_str(), "pending" | "accepted")) {
            return None;
        }
        if !force && self.tick.saturating_sub(
                self.last_faction_demand_tick)
            < self.params.factions.check_interval_ticks {
            return None;
        }
        self.last_faction_demand_tick = self.tick;
        let mut best: Option<(String, Vec<u32>, f32)> = None;
        for faction in ["commander_circle", "autonomists",
                        "independents"] {
            let members = self.faction_members(faction);
            if members.len() < self.params.factions.min_members
                && !force { continue; }
            if members.is_empty() { continue; }
            let grievance: f32 = members.iter()
                .filter_map(|id| self.pawns.iter()
                    .find(|p| p.id == *id))
                .map(|p| p.jealousy + p.defiance
                    + (50.0 - p.mood).max(0.0)
                    + Self::pawn_max_severity(p) * 60.0)
                .sum::<f32>() / members.len() as f32;
            if best.as_ref().map_or(true, |(_, _, g)| grievance > *g) {
                best = Some((faction.into(), members, grievance));
            }
        }
        let (faction, members, grievance) = best?;
        if !force && grievance
            < self.params.factions.grievance_threshold {
            return None;
        }
        let sick = members.iter().any(|id| self.pawns.iter()
            .find(|p| p.id == *id)
            .map_or(false, |p| !p.conditions.is_empty()));
        let tired = members.iter().any(|id| self.pawns.iter()
            .find(|p| p.id == *id)
            .map_or(false, |p| p.sleep < 35.0));
        let pop = self.pawns.iter().filter(|p| p.alive).count()
            as i64;
        let (kind, target) = if sick {
            ("medical_care", 3)
        } else if self.stock_of("clean_water") < pop {
            ("water_security", pop * 2)
        } else if self.stock_of("food")
            + self.stock_of("preserved_food") < pop * 2 {
            ("food_security", pop * 3)
        } else if tired {
            ("rest", 0)
        } else { ("recognition", 0) };
        let id = self.next_faction_demand_id;
        self.next_faction_demand_id += 1;
        let baseline = self.demand_current_count(kind);
        self.faction_demands.push(FactionDemand { id,
            faction: faction.clone(), kind: kind.into(),
            status: "pending".into(), created_tick: self.tick,
            deadline_tick: self.tick
                + self.params.factions.demand_deadline_ticks,
            members: members.clone(), support: grievance,
            target_count: target, baseline_count: baseline });
        self.emit("faction_demand", members.first().copied(),
            &[("faction", faction), ("demand", kind.to_string()),
              ("id", id.to_string())]);
        Some(id)
    }
    fn demand_fulfilled(&self, d: &FactionDemand) -> bool {
        match d.kind.as_str() {
            "medical_care" => self.demand_current_count(&d.kind)
                >= d.target_count
                && !d.members.iter().any(|id| self.pawns.iter()
                    .find(|p| p.id == *id)
                    .map_or(false, |p| !p.conditions.is_empty())),
            "food_security" | "water_security" =>
                self.demand_current_count(&d.kind) >= d.target_count,
            "rest" => d.members.iter().all(|id| self.pawns.iter()
                .find(|p| p.id == *id)
                .map_or(true, |p| p.sleep >= 60.0)),
            // recognition is fulfilled by accepting it (the
            // commander publicly acknowledges the faction)
            "recognition" => d.status == "accepted",
            _ => false,
        }
    }
    fn settle_faction_demand(&mut self, idx: usize, outcome: &str) {
        let d = self.faction_demands[idx].clone();
        self.faction_demands[idx].status = outcome.into();
        let trust_delta = match outcome {
            "fulfilled" => self.params.factions.fulfilled_trust,
            "refused" => self.params.factions.refused_trust,
            _ => self.params.factions.expired_trust,
        };
        for pid in &d.members {
            if let Some(p) = self.pawns.iter_mut()
                .find(|p| p.id == *pid) {
                p.player_trust = (p.player_trust + trust_delta)
                    .clamp(-100.0, 100.0);
                if outcome == "fulfilled" {
                    p.jealousy = (p.jealousy - 12.0).max(0.0);
                    p.defiance = (p.defiance - 10.0).max(0.0);
                    p.mission_thought = Some((
                        "mood.faction_demand_fulfilled".into(), 8.0,
                        self.tick + 1800));
                } else {
                    p.jealousy = (p.jealousy + 10.0).min(100.0);
                    p.defiance = (p.defiance + 12.0).min(100.0);
                    p.mission_thought = Some((
                        "mood.faction_demand_refused".into(), -8.0,
                        self.tick + 1800));
                }
            }
        }
        self.emit(match outcome {
                "fulfilled" => "faction_demand_fulfilled",
                "refused" => "faction_demand_refused",
                _ => "faction_demand_expired",
            }, d.members.first().copied(),
            &[("faction", d.faction.clone()),
              ("demand", d.kind.clone()),
              ("id", d.id.to_string())]);
    }
    fn tick_faction_demands(&mut self) {
        for idx in 0..self.faction_demands.len() {
            let d = self.faction_demands[idx].clone();
            if d.status == "accepted" && self.demand_fulfilled(&d) {
                self.settle_faction_demand(idx, "fulfilled");
            } else if matches!(d.status.as_str(),
                                "pending" | "accepted")
                && self.tick > d.deadline_tick {
                self.settle_faction_demand(idx, "expired");
            }
        }
        if self.tick % self.params.factions
            .check_interval_ticks.max(1) == 0 && self.tick > 1050 {
            self.maybe_generate_faction_demand(false);
        }
    }
    pub fn apply_faction_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let id = v["id"].as_u64()
            .or_else(|| v["demand_id"].as_u64())
            .ok_or("demand id required")? as u32;
        let idx = self.faction_demands.iter()
            .position(|d| d.id == id)
            .ok_or_else(|| format!("no faction demand {id}"))?;
        match v["op"].as_str().unwrap_or("") {
            "accept" => {
                if self.faction_demands[idx].status != "pending" {
                    return Err("demand not pending".into());
                }
                self.faction_demands[idx].status = "accepted".into();
                let d = self.faction_demands[idx].clone();
                self.emit("faction_demand_accepted",
                    d.members.first().copied(),
                    &[("faction", d.faction.clone()),
                      ("demand", d.kind.clone()),
                      ("id", id.to_string())]);
                if self.demand_fulfilled(&d) {
                    self.settle_faction_demand(idx, "fulfilled");
                }
                Ok(serde_json::json!({"id": id,
                    "status": self.faction_demands[idx].status}))
            }
            "refuse" => {
                if !matches!(self.faction_demands[idx].status
                    .as_str(), "pending" | "accepted") {
                    return Err("demand already settled".into());
                }
                self.settle_faction_demand(idx, "refused");
                Ok(serde_json::json!({"id": id,
                    "status": "refused"}))
            }
            op => Err(format!("unknown faction op {op}")),
        }
    }
    pub fn factions_snapshot(&self) -> serde_json::Value {
        let mut factions = vec![];
        for faction in ["commander_circle", "autonomists",
                        "independents"] {
            let members = self.faction_members(faction);
            if members.is_empty() { continue; }
            let avg = |f: &dyn Fn(&Pawn) -> f32| -> f32 {
                members.iter().filter_map(|id| self.pawns.iter()
                    .find(|p| p.id == *id)).map(f).sum::<f32>()
                    / members.len() as f32 };
            factions.push(serde_json::json!({
                "id": faction, "faction": faction,
                "grievance": avg(&|p| p.jealousy + p.defiance
                    + (50.0 - p.mood).max(0.0)
                    + Self::pawn_max_severity(p) * 60.0),
                "members": members,
                "member_names": members.iter().filter_map(|id|
                    self.pawns.iter().find(|p| p.id == *id)
                        .map(|p| p.name.clone())).collect::<Vec<_>>(),
                "avg_mood": avg(&|p| p.mood),
                "avg_jealousy": avg(&|p| p.jealousy),
                "avg_defiance": avg(&|p| p.defiance),
                "avg_trust": avg(&|p| p.player_trust),
            }));
        }
        serde_json::json!({
            "factions": factions.clone(),
            "groups": factions,
            "demands": self.faction_demands.iter().rev().take(12)
                .map(|d| serde_json::json!({
                    "id": d.id, "faction": d.faction,
                    "kind": d.kind, "status": d.status,
                    "created_tick": d.created_tick,
                    "deadline_tick": d.deadline_tick,
                    "members": d.members, "support": d.support,
                    "target_count": d.target_count,
                    "current_count":
                        self.demand_current_count(&d.kind),
                    "detail": format!("{} {}/{}",
                        d.kind,
                        self.demand_current_count(&d.kind),
                        d.target_count),
                })).collect::<Vec<_>>(),
        })
    }

    /// Inspector health block: stored injury/burn/illness
    /// conditions (severity/bleeding/immunity/treatment) plus
    /// derived starvation/exhaustion need states. Hunger,
    /// exhaustion, pain and overload drag the capacities down.
    pub fn pawn_health(&self, p: &Pawn) -> serde_json::Value {
        if !p.alive {
            return serde_json::json!({
                "overall": 0.0, "mobility": 0.0,
                "consciousness": 0.0, "manipulation": 0.0,
                "bleeding": 0.0, "conditions": [],
                "downed": false,
                "medical_policy": p.medical_policy });
        }
        // need factors: 1.0 while comfortable, easing down as the
        // need empties (never to 0 -- no collapse system yet)
        let hunger_f = if p.hunger >= 35.0 { 1.0 }
            else { 0.7 + 0.3 * (p.hunger / 35.0).clamp(0.0, 1.0) };
        let sleep_f = if p.sleep >= 50.0 { 1.0 }
            else { 0.55 + 0.45 * (p.sleep / 50.0).clamp(0.0, 1.0) };
        let gear = self.pawn_gear(p);
        let load = gear["load_kg"].as_f64().unwrap_or(0.0) as f32;
        let cap = gear["capacity_kg"].as_f64().unwrap_or(1.0) as f32;
        let overload_f = if load <= cap || cap <= 0.0 { 1.0 }
            else { (cap / load).clamp(0.5, 1.0) };
        let severity = Self::pawn_max_severity(p);
        let pain_f = 1.0 - severity * 0.7;
        let consciousness = (hunger_f.min(sleep_f) * pain_f)
            .clamp(0.0, 1.0);
        let leg = if Self::has_prosthetic(p, "prosthetic_leg") {
            1.0 + self.params.medical.prosthetic_move_bonus
        } else { 1.0 };
        let arm = if Self::has_prosthetic(p, "prosthetic_arm") {
            1.0 + self.params.medical.prosthetic_work_bonus
        } else { 1.0 };
        let mobility = (hunger_f.min(sleep_f) * overload_f
            * (1.0 - severity * 0.55) * leg).clamp(0.0, 1.0);
        let manipulation = (((hunger_f + sleep_f) / 2.0)
            * (1.0 - severity * 0.45) * arm).clamp(0.0, 1.0);
        let overall = ((mobility + consciousness + manipulation)
            / 3.0).clamp(0.0, 1.0);
        let mut conditions: Vec<serde_json::Value> =
            p.conditions.iter().map(|c| serde_json::json!({
                "kind": c.kind, "body_part": c.body_part,
                "severity": c.severity,
                "progress": c.severity, "immunity": c.immunity,
                "bleeding": c.bleeding,
                "treated_quality": c.treated_quality,
                "since_tick": c.since_tick,
                "source": c.source })).collect();
        if p.hunger < 15.0 {
            let sev = (1.0 - p.hunger / 15.0).clamp(0.0, 1.0);
            conditions.push(serde_json::json!({
                "kind": "starvation", "severity": sev,
                "progress": sev, "immunity": 0.0 }));
        }
        if p.sleep < 10.0 {
            let sev = (1.0 - p.sleep / 10.0).clamp(0.0, 1.0);
            conditions.push(serde_json::json!({
                "kind": "exhaustion", "severity": sev,
                "progress": sev, "immunity": 0.0 }));
        }
        serde_json::json!({
            "overall": overall, "mobility": mobility,
            "consciousness": consciousness,
            "manipulation": manipulation,
            "bleeding": p.conditions.iter()
                .map(|c| c.bleeding).sum::<f32>(),
            "conditions": conditions,
            "needs_bed_rest": self.needs_bed_rest(p),
            "downed": self.pawn_downed(p),
            "max_severity": severity,
            "medical_policy": p.medical_policy })
    }
    pub fn item_kg(&self, item: &str) -> f32 {
        self.params.gear.item_kg.get(item).copied().unwrap_or(1.0)
    }
    /// Inspector gear block: carrying comes from the live job
    /// (item stack or relocated furniture); weapon is the
    /// equipped club/bow (combat). capacity is
    /// Attributes.carry_kg (params.gear fallback).
    pub fn pawn_gear(&self, p: &Pawn) -> serde_json::Value {
        let (carrying, count, load) = match p.job.as_ref() {
            Some(j) if j.carrying.is_some() => {
                let (item, n) = j.carrying.clone().unwrap();
                let load = self.item_kg(&item) * n as f32;
                (Some(item), n, load)
            }
            Some(j) if j.carrying_object.is_some() => (
                j.carrying_object.clone(), 1,
                self.params.gear.furniture_kg),
            _ => (None, 0, 0.0),
        };
        let capacity = p.attr.as_ref().map(|a| a.carry_kg)
            .filter(|c| *c > 0.0)
            .unwrap_or(self.params.gear.default_carry_kg);
        serde_json::json!({
            "clothing": p.clothing,
            "weapon": p.weapon,
            "carrying": carrying,
            "carrying_count": count,
            "load_kg": load,
            "capacity_kg": capacity,
            "prosthetics": p.prosthetics })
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
                "drafted": p.drafted,
                "weapon": p.weapon,
                "weapon_detail": p.weapon.as_ref().map(|w| {
                    let (range, damage, cooldown, skill) =
                        self.weapon_stats(Some(w));
                    serde_json::json!({"id": w, "range": range,
                        "damage": damage,
                        "cooldown_ticks": cooldown,
                        "skill": skill}) }),
                "attack_target": p.attack_target,
                "downed": self.pawn_downed(p),
                "clothing": p.clothing,
                "prosthetics": p.prosthetics,
                "away": p.away,
                "expedition_id": p.expedition_id,
                "leader_assignment": p.leader_assignment,
                "needs_rescue": self.needs_rescue(p),
                "health": self.pawn_health(p),
                "gear": self.pawn_gear(p),
                "player_affection": p.player_affection,
                "player_trust": p.player_trust,
                "social_status": p.social_status,
                "social_influence": p.social_influence,
                "jealousy": p.jealousy,
                "defiance": p.defiance,
                "faction": p.faction,
                "is_leader": self.leader_id == Some(p.id),
                "mood_sources": p.mood_sources.iter().map(|(k, v)|
                    serde_json::json!({"key": k, "value": v}))
                    .collect::<Vec<_>>(),
                "social_focus": p.social_focus.map(|fid|
                    serde_json::json!({"id": fid,
                        "name": self.pawns.iter()
                            .find(|q| q.id == fid)
                            .map(|q| q.name.clone()),
                        "since": p.focus_since})),
                "indoor": self.is_indoor(p.x, p.y),
                "room": self.room_at(p.x, p.y).map(|r|
                    serde_json::json!({"id": r.id,
                        "label_key": r.label_key,
                        "purpose": r.purpose})),
                "temp": self.temp_at(p.x, p.y),
                "comm_coverage": self.comm_coverage(p),
                "skills": p.attr.as_ref().map(|a| a.skills.iter()
                    .map(|(k, v)| (k.clone(), serde_json::json!({
                        "level": v.level, "passion": v.passion,
                        "xp": v.xp,
                        "xp_needed": self.skill_xp_needed(v.level),
                        "xp_progress": if v.level >= 20 { 1.0 }
                            else { (v.xp / self.skill_xp_needed(
                                v.level)).clamp(0.0, 1.0) } })))
                    .collect::<std::collections::BTreeMap<_, _>>()),
            }))
        .collect()
    }

    /// Batched snapshot for the Godot client (spec ch.4A: diff/snapshot, no per-entity calls).
    pub fn snapshot(&self) -> serde_json::Value {
        let save_block = serde_json::json!({
            "mode": self.save_settings.mode,
            "autosave": self.save_settings.autosave,
            "autosave_due": self.autosave_due,
            "last_autosave_tick": self.last_autosave_tick,
            "meta": self.save_meta()});
        serde_json::json!({
            "version": VERSION,
            "tick": self.tick, "w": self.w, "h": self.h,
            "world_seed": self.world_seed,
            "share_code": self.share_code(),
            "hostiles": self.hostiles_snapshot(),
            "tutorial": self.tutorial_snapshot(),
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
            "weather": self.weather_snapshot(),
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
                        "stored_item": st.and_then(|s| s.stored_item.clone()),
                        "stored_count": st.map(|s| s.stored_count),
                        "tank_capacity": if k == ObjKind::WaterTank {
                            Some(self.tank_capacity()) } else { None },
                        "bed_owner": self.pawns.iter()
                            .find(|q| q.alive && q.bed == Some((x, y)))
                            .map(|q| q.id),
                        "uses": st.map(|s| s.uses),
                        "uses_since_maintenance":
                            st.map(|s| s.uses_since_maintenance),
                        "fault_risk": self.fault_probability(x, y),
                        "burning": st.map(|s| s.burning),
                        "broken": st.map(|s| s.broken),
                        "powered": self.object_powered(x, y),
                        "power_output": self.object_power_output(x, y),
                        "power_use": self.object_power_use(x, y),
                        "fuel": st.map(|s| s.fuel),
                        "sprinkler_radius": if k == ObjKind::Sprinkler {
                            Some(self.params.agriculture
                                .sprinkler_radius) } else { None },
                        "sprinkler_active": if k
                            == ObjKind::Sprinkler {
                            Some(self.sprinkler_active(x, y))
                        } else { None },
                        "battery_capacity": if k == ObjKind::Battery {
                            Some(self.params.power.battery_capacity)
                        } else { None },
                        "indoor": self.is_indoor(x, y),
                        "regrow_in": st.and_then(|s| s.regrow_at)
                            .map(|t| t.saturating_sub(self.tick))})
                }).collect::<Vec<_>>(),
            "resources": self.resources,
            "water": {"raw": self.stock_of("raw_water"),
                "clean": self.stock_of("clean_water"),
                "tank_raw": self.tank_stored("raw_water"),
                "tank_clean": self.tank_stored("clean_water"),
                "tanks": self.tank_cells().len(),
                "tank_capacity": self.tank_capacity(),
                "tank_capacity_total": self.tank_capacity_total(),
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
            "research": self.research_snapshot(),
            "power": self.power_snapshot(),
            "commitments": self.commitments,
            "decisions": self.decisions.iter().rev().take(12).collect::<Vec<_>>(),
            "items": self.items, "blueprints": self.blueprints,
            "animals": self.animals_snapshot(),
            "trade": self.trade_snapshot(),
            "factions": self.factions_snapshot(),
            "blueprint_groups": self.blueprint_groups(),
            "prefabs": prefab_defs(), "blueprint_defs": self.blueprint_defs_snapshot(),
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
            "recipes": self.recipe_defs_snapshot(),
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
            "incidents": self.incidents.iter()
                .filter(|i| i.status == "active"
                    || i.status == "pending")
                .collect::<Vec<_>>(),
            "expeditions": self.expeditions_snapshot(),
            "maps": self.maps,
            "outdoor_temp": self.outdoor_temp(),
            "event_details": self.events.iter().rev().take(12)
                .map(|e| serde_json::json!({
                    "tick": e.tick, "kind": e.kind,
                    "pawn_id": e.pawn_id, "params": e.params,
                    "text": self.render_event(e),
                    "x": e.params.get("x")
                        .and_then(|v| v.parse::<i32>().ok())
                        .or_else(|| e.pawn_id.and_then(|pid|
                            self.pawns.iter()
                                .find(|q| q.id == pid)
                                .map(|q| q.x))),
                    "y": e.params.get("y")
                        .and_then(|v| v.parse::<i32>().ok())
                        .or_else(|| e.pawn_id.and_then(|pid|
                            self.pawns.iter()
                                .find(|q| q.id == pid)
                                .map(|q| q.y))),
                })).collect::<Vec<_>>(),
            "missions": self.missions_snapshot(),
            "animals": self.animals_snapshot(),
            "trade": self.trade_snapshot(),
            "factions": self.factions_snapshot(),
            "leader_id": self.leader_id,
            "leader": self.leader_snapshot(),
            "save": save_block,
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
            "weather": self.weather_snapshot(),
            "pawn": {"id": p.id, "name": p.name,
                "drafted": p.drafted,
                "health": self.pawn_health(p),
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
        // mood = needs base + thought sources (bed/crisis/etc.),
        // and the breakdown sums to the mood value
        let base = p.hunger * 0.25 + p.sleep * 0.2 + p.belonging * 0.2
            + p.entertainment * 0.1 + p.hygiene * 0.1 + p.safety * 0.15;
        assert!(!p.mood_sources.is_empty(), "mood breakdown stored");
        assert!((p.mood_sources[0].1 - base).abs() < 1.0,
            "needs base {} vs {}", p.mood_sources[0].1, base);
        let expect = p.mood_sources.iter().map(|(_, v)| v)
            .sum::<f32>().clamp(0.0, 100.0);
        assert!((p.mood - expect).abs() < 0.5, "mood {} vs sources {}", p.mood, expect);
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
        assert_eq!(sim.social_log.len(), 2, "speaker + listener reply");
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
    fn field_diff_roundtrip_and_shrinks_payload() {
        let mut sim = Sim::new(42);
        sim.run(300);
        let full1 = sim.snapshot();
        assert_eq!(full1["version"], crate::VERSION);
        sim.run(120);
        let full2 = sim.snapshot();
        let (diff, is_diff) = crate::snapshot_payload(Some(&full1), &full2);
        assert!(is_diff, "steady-state update must travel as diff");
        let (dl, fl) = (diff.to_string().len(), full2.to_string().len());
        eprintln!("snapshot full={fl}B diff={dl}B ({:.1}%)",
                  dl as f64 * 100.0 / fl as f64);
        assert!(dl * 2 < fl, "diff {dl}B must be < half of full {fl}B");
        assert_eq!(diff["base_tick"], full1["tick"]);
        // merge must reconstruct full2 (keyed arrays may reorder)
        let merged = crate::apply_snapshot_diff(&full1, &diff);
        let canon = |v: &serde_json::Value| {
            let mut v = v.clone();
            if let Some(o) = v.as_object_mut() {
                for (k, val) in o.iter_mut() {
                    if let Some(a) = val.as_array_mut() {
                        if a.iter().all(|e| e.is_object()) {
                            a.sort_by_key(|e| e.to_string());
                        }
                        let _ = k;
                    }
                }
            }
            v
        };
        assert_eq!(canon(&merged), canon(&full2));
        // no base -> full; identical -> tiny diff
        assert!(!crate::snapshot_payload(None, &full2).1);
        let (same, _) = crate::snapshot_payload(Some(&full2), &full2);
        assert!(same.to_string().len() < 200);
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
        // overlapping placement: earlier blueprint wins, overlap
        // cells skip without charging (Hu 2026-12-29)
        let gid2 = sim.place_prefab("cabin2", 21, 20, 0).unwrap();
        let cells2 = sim.blueprints.iter()
            .filter(|b| b.group_id == Some(gid2)).count();
        assert!(cells2 < cells,
            "overlap skipped: {cells2} < {cells}");
        sim.cancel_blueprint_group(gid2).unwrap();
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
        assert_eq!(sim.object_at(48, 48), Some(ObjKind::SleepingBag));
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
        assert_eq!(sim.object_at(44, 44), Some(ObjKind::SleepingBag));
        assert_eq!(sim.object_state_at(44, 44).unwrap().durability, 37,
            "durability travels with the furniture");
        assert!(sim.has_event("object_moved",
            Some(("structure", "sleeping_bag"))));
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
        assert_eq!(sim2.object_at(48, 48), Some(ObjKind::SleepingBag));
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
        assert_eq!(sim3.object_at(48, 48), Some(ObjKind::SleepingBag));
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
            carrying_state: None, phase: 1, work_acc: 0.0, target_id: None });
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
        assert_eq!(sim.object_at(48, 48), Some(ObjKind::SleepingBag));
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
    fn water_tanks_store_separate_fluids_and_overflow() {
        // ONI reservoir (Hu 2026-12-29): one fluid per tank,
        // capacity from params, overflow stays as stacks.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.set_object(47, 52, Some(ObjKind::WaterTank));
        sim.set_object(48, 52, Some(ObjKind::WaterTank));
        assert_eq!(sim.tank_capacity(), 50);
        assert_eq!(sim.tank_capacity_total(), 100);
        // raw fills tank 1 (50) + tank 2 (10); clean then has no
        // accepting tank (both locked raw) -> all leftover
        assert_eq!(sim.deposit_water("raw_water", 60, (50, 50)), 0);
        assert_eq!(sim.tank_stored("raw_water"), 60);
        assert_eq!(sim.stock_of("raw_water"), 60,
            "tank contents count as stock");
        assert_eq!(sim.deposit_water("clean_water", 5, (50, 50)), 5,
            "raw tanks never accept clean water (分缸)");
        // overflow: 60 more raw, only 40 space left
        assert_eq!(sim.deposit_water("raw_water", 60, (50, 50)), 20);
        assert_eq!(sim.tank_stored("raw_water"), 100);
        // deduct draws tanks first; draining unlocks the fluid type
        sim.deduct("raw_water", 100);
        assert_eq!(sim.tank_stored("raw_water"), 0);
        assert_eq!(sim.deposit_water("clean_water", 7, (50, 50)), 0,
            "empty tank accepts the other fluid");
        // drink draws from the clean tank
        sim.submit_intent(Intent { pawn_id: 0,
            action_id: "core:drink_water".into(),
            params: serde_json::json!({}), source: "player".into() })
            .unwrap();
        assert_eq!(sim.tank_stored("clean_water"), 6);
        assert_eq!(sim.pawns[0].job.as_ref().map(|j| (j.tx, j.ty)),
            sim.nearest_tank_for("clean_water", (50, 50))
                .map(|_| (sim.pawns[0].job.as_ref().unwrap().tx,
                          sim.pawns[0].job.as_ref().unwrap().ty)));
        // snapshot exposes level + totals for map/top bar
        let snap = sim.snapshot();
        assert_eq!(snap["water"]["tank_clean"], 6);
        assert_eq!(snap["water"]["tank_capacity_total"], 100);
        let tank = snap["objects"].as_array().unwrap().iter()
            .find(|o| o["kind"] == 13
                && o["stored_item"] == "clean_water").unwrap();
        assert_eq!(tank["stored_count"], 6);
        assert_eq!(tank["tank_capacity"], 50);
        // save/load keeps tank contents
        let saved = sim.save_json();
        let mut sim2 = Sim::new(1);
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.tank_stored("clean_water"), 6);
        assert_eq!(sim.state_hash(), sim2.state_hash());
    }

    #[test]
    fn hauled_water_goes_to_tank_and_demolish_refunds() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.set_object(47, 52, Some(ObjKind::WaterTank));
        // loose clean water on the ground is hauled into the tank,
        // not the stockpile
        sim.spawn_item("clean_water", 6, 45, 52);
        for _ in 0..1500 {
            sim.step();
            if sim.tank_stored("clean_water") >= 6 { break; }
        }
        assert_eq!(sim.tank_stored("clean_water"), 6,
            "hauled water deposited in tank: stock={:?}",
            sim.stock_map());
        // demolish returns stored water as stacks + half planks
        sim.designate("demolish", 47, 52).unwrap();
        for _ in 0..3000 {
            sim.step();
            if sim.object_at(47, 52).is_none() { break; }
        }
        assert_eq!(sim.object_at(47, 52), None, "tank demolished");
        assert!(sim.stock_of("clean_water") >= 6,
            "stored water refunded, not destroyed: {:?}",
            sim.stock_map());
    }

    #[test]
    fn save_system_settings_autosave_and_export_import() {
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.load_characters(
            include_str!("../../mods/characters/characters.json"))
            .unwrap();
        // settings validation
        assert!(sim.apply_save_cmd(&serde_json::json!(
            {"op": "settings", "mode": "ironman",
             "autosave": "event"})).is_ok());
        assert!(sim.apply_save_cmd(&serde_json::json!(
            {"op": "settings", "mode": "nope",
             "autosave": "daily"})).is_err());
        // event autosave: structure completed sets due, ack clears
        sim.emit("structure_completed", None,
                 &[("structure", "wall".into())]);
        assert!(sim.autosave_due);
        assert!(sim.take_autosave_due());
        assert!(!sim.take_autosave_due());
        // daily autosave at day boundary
        sim.apply_save_cmd(&serde_json::json!(
            {"op": "settings", "mode": "free",
             "autosave": "daily"})).unwrap();
        sim.tick = sim.params.daynight.ticks_per_day;
        sim.step();
        assert!(sim.autosave_due, "daily autosave due at boundary");
        sim.take_autosave_due();
        // meta + export/import roundtrip (wrapper and raw)
        let meta = sim.save_meta();
        assert_eq!(meta["population"], 8);
        assert!(meta["day"].as_u64().unwrap() >= 2);
        let exported = sim.apply_save_cmd(
            &serde_json::json!({"op": "export"})).unwrap();
        let hash = sim.state_hash();
        let mut sim2 = Sim::new(1);
        sim2.load_mod_actions(WORKSHOP).unwrap();
        sim2.apply_save_cmd(&serde_json::json!({"op": "import",
            "data": serde_json::json!({"meta": exported["meta"],
                "data": exported["data"]}).to_string()})).unwrap();
        assert_eq!(sim2.state_hash(), hash);
        assert_eq!(sim2.save_settings.mode, "free");
        // snapshot carries save block for the UI
        let snap = sim.snapshot();
        assert_eq!(snap["save"]["mode"], "free");
        assert_eq!(snap["save"]["autosave"], "daily");
        assert_eq!(snap["save"]["meta"]["population"], 8);
    }

    #[test]
    fn blueprint_clears_resources_first_and_overlap_skips() {
        // Hu 2026-12-29: tree/berry/mineral/items on a blueprint
        // cell are harvested/hauled first, never vanish; overlap:
        // earlier blueprint wins, later skips without charging.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.spawn_item("plank", 20, 50, 50);
        sim.spawn_item("wood", 20, 50, 50);
        // wall on a tree cell -> chop designation, build gated
        sim.set_object(44, 44, Some(ObjKind::Tree));
        let bp = sim.place_blueprint("wall_wood", 44, 44).unwrap();
        assert!(sim.designations.iter().any(|d|
            d.kind == "chop" && d.x == 44 && d.y == 44),
            "auto chop designation");
        assert!(sim.blueprint_cell_blocked(44, 44));
        // overlap: second blueprint same cell/layer returns first
        let bp2 = sim.place_blueprint("wall_stone", 44, 44).unwrap();
        assert_eq!(bp, bp2, "earlier blueprint wins");
        assert_eq!(sim.blueprints.iter()
            .filter(|b| !b.done && b.x == 44 && b.y == 44).count(), 1);
        let wood_before = sim.stock_of("wood");
        for _ in 0..4000 {
            sim.step();
            if sim.object_at(44, 44) == Some(ObjKind::Wall) { break; }
        }
        assert_eq!(sim.object_at(44, 44), Some(ObjKind::Wall),
            "wall built after clearing");
        assert!(sim.stock_of("wood") >= wood_before,
            "chopped wood entered stock, not vanished: {} -> {}",
            wood_before, sim.stock_of("wood"));
        // berry bush + mineral + loose item clearing designations
        sim.set_object(45, 44, Some(ObjKind::BerryBush));
        sim.place_blueprint("floor", 45, 44).unwrap();
        assert!(sim.designations.iter().any(|d|
            d.kind == "gather" && d.x == 45 && d.y == 44));
        let (nx, ny) = (42, 42); // guaranteed stone node
        sim.set_object(nx, ny, None);
        sim.place_blueprint("floor", nx, ny).unwrap();
        assert!(sim.designations.iter().any(|d|
            d.kind == "mine" && d.x == nx && d.y == ny),
            "mineral node mined before building");
        sim.set_object(46, 44, None);
        sim.spawn_item("food", 3, 46, 44);
        sim.place_blueprint("bed", 46, 44).unwrap();
        assert!(sim.designations.iter().any(|d|
            d.kind == "haul" && d.x == 46 && d.y == 44),
            "loose items hauled away first");
        // workshop prefab exists and overlaps skip
        let g = sim.place_prefab("workshop", 62, 30, 0).unwrap();
        let cells1 = sim.blueprints.iter()
            .filter(|b| b.group_id == Some(g)).count();
        assert!(cells1 > 40, "workshop cells {cells1}");
        let g2 = sim.place_prefab("workshop", 62, 30, 0).unwrap();
        let cells2 = sim.blueprints.iter()
            .filter(|b| b.group_id == Some(g2)).count();
        assert_eq!(cells2, 0, "full overlap: everything skipped");
    }

    #[test]
    fn indoor_rooms_sleeping_bag_and_mood_sources() {
        // Hu 2026-12-29: starting sleeping bags (not beds), indoor
        // = enclosed space, outdoor sleep / no dedicated bed /
        // resource crisis all enter the mood breakdown.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        assert_eq!(sim.object_at(48, 48),
            Some(ObjKind::SleepingBag), "starting bag, not bed");
        // enclose a 3x3 room with a bed inside
        for x in 40..=44 { for y in 40..=44 {
            sim.set_object(x, y, None);
        }}
        for x in 40..=44 {
            sim.set_object(x, 40, Some(ObjKind::Wall));
            sim.set_object(x, 44, Some(ObjKind::Wall));
        }
        for y in 41..=43 {
            sim.set_object(40, y, Some(ObjKind::Wall));
            sim.set_object(44, y, Some(ObjKind::Wall));
        }
        sim.set_object(42, 44, Some(ObjKind::Door));
        sim.set_object(41, 41, Some(ObjKind::Bed));
        sim.ensure_rooms();
        assert!(sim.is_indoor(42, 42), "enclosed = indoor");
        assert!(!sim.is_indoor(50, 50), "camp = outdoor");
        assert_eq!(sim.room_at(42, 42).unwrap().purpose, "bedroom");
        // mood: no bed + no water/food crisis sources present
        sim.pawns[0].x = 50; sim.pawns[0].y = 50;
        let (_mood, sources) = sim.compute_mood(0);
        let keys: Vec<&str> = sources.iter()
            .map(|(k, _)| k.as_str()).collect();
        assert!(keys.contains(&"mood.no_dedicated_bed"), "{keys:?}");
        assert!(keys.contains(&"mood.water_shortage"), "{keys:?}");
        assert!(keys.contains(&"mood.food_shortage"), "{keys:?}");
        assert!(keys.contains(&"mood.resource_crisis"), "{keys:?}");
        // assign the indoor bed: own bed + bedroom bonus, crisis
        // sources clear when stock recovers
        sim.assign_bed(0, Some((41, 41))).unwrap();
        sim.spawn_item("clean_water", 20, 50, 50);
        sim.spawn_item("food", 20, 50, 50);
        sim.pawns[0].x = 42; sim.pawns[0].y = 42;
        let (mood2, sources2) = sim.compute_mood(0);
        let keys2: Vec<&str> = sources2.iter()
            .map(|(k, _)| k.as_str()).collect();
        assert!(keys2.contains(&"mood.own_bed"), "{keys2:?}");
        assert!(keys2.contains(&"mood.bedroom_room"), "{keys2:?}");
        assert!(keys2.contains(&"mood.indoor_comfort"), "{keys2:?}");
        assert!(!keys2.contains(&"mood.water_shortage"));
        assert!(mood2 > 0.0);
        // sleeping outdoors sets the lingering thought
        sim.pawns[1].sleep = 10.0;
        sim.submit_intent(Intent { pawn_id: 1,
            action_id: "core:sleep".into(),
            params: serde_json::json!({"x": 48, "y": 48}),
            source: "player".into() }).unwrap();
        for _ in 0..600 {
            sim.step();
            if sim.pawns[1].sleep_thought.is_some() { break; }
        }
        let (key, v, _until) =
            sim.pawns[1].sleep_thought.clone().unwrap();
        assert_eq!(key, "mood.slept_outdoors");
        assert!(v < 0.0);
        // snapshot carries breakdown + indoor + focus fields
        let snap = sim.snapshot();
        assert!(snap["pawns"][0]["mood_sources"].is_array());
        assert!(snap["pawns"][0]["indoor"].is_boolean());
        assert!(snap["rooms"].as_array().unwrap().iter()
            .any(|r| r["purpose"] == "bedroom"));
    }

    #[test]
    fn social_focus_present_listener_reply_and_invite() {
        // Hu 2026-12-29: listener must be present, reply is
        // two-way, invitation really sends both to fetch water,
        // focus has a switch cooldown.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.load_characters(
            include_str!("../../mods/characters/characters.json"))
            .unwrap();
        // nobody near pawn 0: no speech to an absent person
        for (i, p) in sim.pawns.iter_mut().enumerate() {
            p.x = 10 + (i as i32) * 10; p.y = 10;
            p.job = None;
        }
        sim.pawns[0].x = 50; sim.pawns[0].y = 50;
        sim.socialize_completed(0);
        assert!(sim.pawns[0].last_speech.is_none(),
            "no line addressed to an absent pawn");
        assert!(sim.social_log.is_empty());
        // pawn 1 present, water shortage -> invite accepted,
        // both fetch, commitment created, focus set both ways
        sim.pawns[1].x = 51; sim.pawns[1].y = 50;
        sim.pawns[0].mood = 80.0; sim.pawns[1].mood = 80.0;
        sim.pawns[1].hunger = 90.0; sim.pawns[1].sleep = 90.0;
        sim.socialize_completed(0);
        assert_eq!(sim.pawns[0].social_focus, Some(1));
        assert_eq!(sim.pawns[1].social_focus, Some(0));
        assert_eq!(sim.pawns[0].last_speech.as_ref()
            .unwrap().listener_id, Some(1));
        assert_eq!(sim.pawns[1].last_speech.as_ref()
            .unwrap().listener_id, Some(0),
            "listener replies to the speaker");
        assert!(sim.rel(0, 1).affection > 0.0
            && sim.rel(1, 0).affection > 0.0,
            "relationship moves both ways");
        assert!(sim.commitments.iter().any(|c|
            c.promiser == 1 && c.promisee == 0
            && c.action_id == "core:fetch_water"),
            "invitation became a commitment");
        assert!(sim.pawns[0].job.as_ref()
            .map_or(false, |j| j.action_id == "core:fetch_water")
            && sim.pawns[1].job.as_ref()
                .map_or(false, |j| j.action_id == "core:fetch_water"),
            "both really go fetch water");
        // focus cooldown: cannot switch immediately
        sim.pawns[2].x = 50; sim.pawns[2].y = 51;
        assert!(!sim.set_social_focus(0, 2),
            "focus switch cooldown");
        assert_eq!(sim.pawns[0].social_focus, Some(1));
    }

    #[test]
    fn fire_tank_leak_and_fault_accumulation() {
        // Hu 2026-12-29: incidents = fire + tank breakage; fault
        // probability accumulates per use, maintenance resets.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.spawn_item("food", 20, 50, 50);
        sim.spawn_item("clean_water", 20, 50, 50);
        // fault accumulation on the stove
        let p0 = sim.fault_probability(51, 50);
        for _ in 0..50 { sim.use_object(51, 50); }
        let p1 = sim.fault_probability(51, 50);
        assert!(p1 > p0, "risk accumulates: {p0} -> {p1}");
        assert_eq!(sim.object_state_at(51, 50).unwrap()
            .uses_since_maintenance, 50);
        // fire: ignite (may already have caught during the 50
        // uses above -- that IS the accumulation working)
        sim.ignite(51, 50);
        assert!(sim.object_state_at(51, 50).unwrap().burning);
        assert!(sim.incidents.iter().any(|i|
            i.kind == "fire" && i.status == "active"));
        let snap = sim.snapshot();
        assert!(snap["incidents"].as_array().unwrap().iter()
            .any(|i| i["kind"] == "fire" && i["x"] == 51));
        assert!(snap["event_details"].as_array().unwrap().iter()
            .any(|e| e["kind"] == "incident_fire" && e["x"] == 51),
            "event carries location for camera jump");
        for _ in 0..2000 {
            sim.step();
            if !sim.object_state_at(51, 50)
                .map_or(false, |st| st.burning) { break; }
        }
        assert!(!sim.object_state_at(51, 50)
            .map_or(false, |st| st.burning), "fire extinguished");
        assert!(sim.incidents.iter().any(|i|
            i.kind == "fire" && i.status == "resolved"));
        // tank breakage: leaks stored water, repair fixes + resets
        sim.set_object(47, 52, Some(ObjKind::WaterTank));
        sim.deposit_water("clean_water", 10, (50, 50));
        assert_eq!(sim.tank_stored("clean_water"), 10);
        assert!(sim.break_tank(47, 52));
        let before = sim.tank_stored("clean_water");
        for _ in 0..400 {
            sim.step();
            if !sim.object_state_at(47, 52)
                .map_or(false, |st| st.broken) { break; }
        }
        assert!(!sim.object_state_at(47, 52)
            .map_or(false, |st| st.broken), "tank repaired");
        let _ = before; // hauling may refill meanwhile
        assert!(sim.incidents.iter().any(|i|
            i.kind == "tank_leak" && i.status == "resolved"));
        assert_eq!(sim.object_state_at(47, 52).unwrap()
            .uses_since_maintenance, 0,
            "maintenance resets fault accumulation");
        // deterministic fault: probability 1 breaks on use
        sim.params.events.tank_break_base_prob = 1.0;
        sim.params.events.fault_prob_cap = 1.0;
        sim.use_object(47, 52);
        assert!(sim.object_state_at(47, 52).unwrap().broken);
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
            crop: "potato".into(), growth: 1.0, sown_tick: 0,
            moisture: 0.35 });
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
    fn physical_power_entities_outage_and_wood_fuel() {
        // Hu 2026-12-29: power is physical entities, no abstract
        // formula; starting old solar + battery; wood generator
        // really consumes wood; outage disables terminal/relay/
        // lamp/heater effects.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        assert_eq!(sim.object_at(53, 48), Some(ObjKind::SolarPanel));
        assert_eq!(sim.object_at(53, 50), Some(ObjKind::Battery));
        sim.recompute_power(false);
        assert_eq!(sim.power_cap, 200.0);
        assert!(sim.power_solar > 0.0,
            "daytime solar from entity: {}", sim.power_solar);
        assert_eq!(sim.power_wind, 0.0, "no turbine, no wind gen");
        assert_eq!(sim.power_wood, 0.0, "no generator, no wood gen");
        let snap = sim.snapshot();
        assert_eq!(snap["power"]["solar_panels"], 1);
        assert_eq!(snap["power"]["batteries"], 1);
        assert!(snap["objects"].as_array().unwrap().iter().any(|o|
            o["kind"] == 20 && o["power_output"].as_f64().unwrap() > 0.0));
        // remove entities -> generation/capacity really drop
        sim.set_object(53, 48, None);
        sim.set_object(53, 50, None);
        sim.power_stored = 50.0;
        sim.recompute_power(false);
        assert_eq!(sim.power_gen, 0.0);
        assert_eq!(sim.power_cap, 0.0);
        assert_eq!(sim.power_stored, 0.0,
            "stored clamps to actual battery capacity");
        // outage: terminal + relay + lamp + heater all fail
        sim.set_object(50, 46, Some(ObjKind::Terminal));
        sim.terminals.push((50, 46));
        sim.has_terminal = true;
        sim.set_object(54, 46, Some(ObjKind::Relay));
        sim.set_object(49, 46, Some(ObjKind::Lamp));
        // enclosed room with heater for temperature check
        for x in 40..=44 { for y in 40..=44 {
            sim.set_object(x, y, None);
        }}
        for x in 40..=44 {
            sim.set_object(x, 40, Some(ObjKind::Wall));
            sim.set_object(x, 44, Some(ObjKind::Wall));
        }
        for y in 40..=44 {
            sim.set_object(40, y, Some(ObjKind::Wall));
            sim.set_object(44, y, Some(ObjKind::Wall));
        }
        sim.set_object(42, 42, Some(ObjKind::Heater));
        sim.rooms_dirty = true;
        sim.ensure_rooms();
        sim.recompute_power(false);
        assert!(sim.power_outage, "no generation/storage = outage");
        assert!(!sim.object_powered(49, 46), "lamp unpowered");
        sim.pawns[0].x = 50; sim.pawns[0].y = 50;
        assert_ne!(sim.comm_coverage(&sim.pawns[0].clone()),
            "terminal", "terminal fails in outage");
        assert_ne!(sim.comm_coverage(&sim.pawns[0].clone()),
            "relay", "relay fails in outage");
        let cold = sim.temp_at(42, 41);
        // restore power: battery + charged storage ends outage
        sim.set_object(53, 50, Some(ObjKind::Battery));
        sim.power_stored = 100.0;
        sim.recompute_power(false);
        assert!(!sim.power_outage);
        assert!(sim.object_powered(49, 46));
        assert_eq!(sim.comm_coverage(&sim.pawns[0].clone()),
            "terminal");
        let warm = sim.temp_at(42, 41);
        assert!(warm > cold,
            "heater warms only when powered: {cold} -> {warm}");
        // relay coverage beyond terminal radius
        sim.set_object(50, 46, None);
        sim.terminals.clear();
        sim.has_terminal = false;
        sim.pawns[0].x = 54; sim.pawns[0].y = 80;
        assert_eq!(sim.comm_coverage(&sim.pawns[0].clone()),
            "relay", "relay radius 40 covers");
        // wood generator consumes real wood and stops without it
        sim.set_object(55, 50, Some(ObjKind::WoodGenerator));
        sim.spawn_item("wood", 2, 50, 50);
        let wood0 = sim.stock_of("wood");
        sim.recompute_power(true);
        assert_eq!(sim.power_wood, 25.0);
        assert_eq!(sim.stock_of("wood"), wood0 - 1,
            "generator refuel deducts wood stock");
        assert!(sim.object_state_at(55, 50).unwrap().fuel > 0.9);
        // drain fuel + no wood -> output stops
        if let Some(st) = sim.object_state.get_mut("55,50") {
            st.fuel = 0.0;
        }
        sim.deduct("wood", sim.stock_of("wood"));
        sim.recompute_power(true);
        assert_eq!(sim.power_wood, 0.0,
            "no wood, generator stops");
        // fault accumulation + breakage + repair for equipment
        sim.spawn_item("wood", 5, 50, 50);
        sim.recompute_power(true);
        let p0 = sim.fault_probability(55, 50);
        assert!(p0 > 0.0);
        for _ in 0..20 { sim.use_object(55, 50); }
        assert!(sim.fault_probability(55, 50) > p0);
        assert!(sim.break_equipment(55, 50));
        sim.recompute_power(false);
        assert_eq!(sim.power_wood, 0.0, "broken generator offline");
        assert!(sim.incidents.iter().any(|i|
            i.kind == "equipment_break" && i.status == "active"));
        sim.spawn_item("food", 20, 50, 50);
        sim.spawn_item("clean_water", 20, 50, 50);
        for _ in 0..2000 {
            sim.step();
            if !sim.object_state_at(55, 50)
                .map_or(false, |st| st.broken) { break; }
        }
        assert!(!sim.object_state_at(55, 50)
            .map_or(false, |st| st.broken), "equipment repaired");
        assert!(sim.incidents.iter().any(|i|
            i.kind == "equipment_break" && i.status == "resolved"));
        assert_eq!(sim.object_state_at(55, 50).unwrap()
            .uses_since_maintenance, 0);
        // save/load preserves entities/fuel/power/tech state
        sim.unlocked_tech.insert("basic_electricity".into());
        if let Some(st) = sim.object_state.get_mut("55,50") {
            st.fuel = 1.25;
        }
        sim.recompute_power(false);
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut sim2 = Sim::new(1);
        sim2.load_mod_actions(WORKSHOP).unwrap();
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.object_at(55, 50),
            Some(ObjKind::WoodGenerator));
        assert!((sim2.object_state_at(55, 50).unwrap().fuel
            - 1.25).abs() < 0.001);
        assert_eq!(sim2.power_cap, sim.power_cap);
        assert!(sim2.unlocked_tech.contains("basic_electricity"));
        assert_eq!(sim2.state_hash(), hash,
            "power save/load reproduces state");
    }

    #[test]
    fn rw_research_prereqs_unlock_buildings_and_recipes() {
        // Hu 2026-12-29: RW research basics first (bench/points/
        // prereqs/unlock buildings+recipes); skill tree later.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        // prereqs enforced
        assert!(sim.choose_tech("solar_power").is_err());
        assert!(sim.choose_tech("relay_network").is_err());
        assert!(sim.choose_tech("advanced_medicine").is_err());
        assert!(sim.choose_tech("nope").is_err());
        // locked building/recipe rejected with tech reason
        let e = sim.place_blueprint("solar_panel", 58, 48)
            .unwrap_err();
        assert_eq!(e, "locked:solar_power");
        assert_eq!(sim.place_blueprint("terminal", 58, 50)
            .unwrap_err(), "locked:comms_terminal");
        assert_eq!(sim.add_bill("make_medicine", "count", 1)
            .unwrap_err(), "locked:basic_medicine");
        // lamp/heater remain buildable (prefabs contain them)
        sim.set_object(58, 52, None);
        assert!(sim.place_blueprint("lamp", 58, 52).is_ok());
        // snapshot defs carry tree data for the UI
        let snap = sim.snapshot();
        let defs = snap["research"]["defs"].as_array().unwrap();
        assert!(defs.len() >= 8);
        let relay = defs.iter().find(|d| d["id"] == "relay_network")
            .unwrap();
        assert_eq!(relay["state"], "locked");
        assert!(relay["prereqs"].as_array().unwrap().iter()
            .any(|p| p == "comms_terminal"));
        assert!(relay["unlocks"].as_array().unwrap().iter()
            .any(|u| u == "relay"));
        let bp = snap["blueprint_defs"].as_array().unwrap().iter()
            .find(|d| d["structure"] == "solar_panel").unwrap();
        assert_eq!(bp["required_tech"], "solar_power");
        assert_eq!(bp["unlocked"], false);
        let rec = snap["recipes"].as_array().unwrap().iter()
            .find(|r| r["id"] == "make_medicine").unwrap();
        assert_eq!(rec["required_tech"], "basic_medicine");
        assert_eq!(rec["unlocked"], false);
        // research basic electricity -> generators unlock,
        // solar/batteries become available but still locked builds
        sim.choose_tech("basic_electricity").unwrap();
        sim.research_points = 1000.0;
        sim.check_tech_unlock();
        assert!(sim.unlocked_tech.contains("basic_electricity"));
        assert!(sim.choose_tech("basic_electricity").is_err(),
            "already unlocked rejected");
        sim.set_object(58, 48, None);
        assert!(sim.place_blueprint("wood_generator", 58, 48)
            .is_ok(), "generator unlocked by basic electricity");
        assert_eq!(sim.place_blueprint("solar_panel", 59, 48)
            .unwrap_err(), "locked:solar_power");
        assert!(sim.tech_available("solar_power"));
        assert!(sim.tech_available("batteries"));
        // solar research unlocks panel building
        sim.choose_tech("solar_power").unwrap();
        sim.research_points = 1000.0;
        sim.check_tech_unlock();
        sim.set_object(59, 48, None);
        assert!(sim.place_blueprint("solar_panel", 59, 48).is_ok());
        // medicine chain: research -> bill -> produced medicine
        sim.choose_tech("basic_medicine").unwrap();
        sim.research_points = 1000.0;
        sim.check_tech_unlock();
        sim.spawn_item("herb", 4, 50, 50);
        sim.spawn_item("food", 20, 50, 50);
        sim.spawn_item("clean_water", 20, 50, 50);
        sim.add_bill("make_medicine", "count", 1).unwrap();
        for _ in 0..3000 {
            sim.step();
            if sim.stock_of("medicine") >= 1 { break; }
        }
        assert!(sim.stock_of("medicine") >= 1,
            "medicine produced: {:?}", sim.stock_map());
        // advanced medicine needs basic first (now satisfied)
        assert!(sim.tech_available("advanced_medicine"));
        // relay needs comms + electricity
        assert!(!sim.tech_available("relay_network"));
        sim.choose_tech("comms_terminal").unwrap();
        sim.research_points = 1000.0;
        sim.check_tech_unlock();
        assert!(sim.tech_available("relay_network"));
        sim.choose_tech("relay_network").unwrap();
        sim.research_points = 1000.0;
        sim.check_tech_unlock();
        sim.set_object(60, 50, None);
        assert!(sim.place_blueprint("relay", 60, 50).is_ok());
    }


    #[test]
    fn commander_mission_house_social_reward_and_jealousy() {
        // Hu 2026-12-29: mission -> trust reward -> status/
        // influence -> jealousy/factions/defiance. Reward social
        // only, never physical goods.
        let mut sim = Sim::new(42);
        sim.load_mod_actions(WORKSHOP).unwrap();
        sim.load_characters(include_str!("../../mods/characters/characters.json")).unwrap();
        let stock_before = sim.stock_map();
        let r = sim.create_mission("建造可住4人的房子").unwrap();
        assert_eq!(r["kind"], "house");
        assert_eq!(r["target_count"], 4);
        assert!(r["blueprint_total"].as_i64().unwrap() > 40,
            "decomposed into cabin blueprints: {r}");
        assert_eq!(r["reward"]["kind"], "social_only");
        assert_eq!(sim.stock_map(), stock_before,
            "publishing a mission creates no goods");
        // parse workshop example + reject unknown
        let (kind, n, _) = sim.parse_mission(
            "建造四個工作間的工作室").unwrap();
        assert_eq!((kind.as_str(), n), ("workshop", 4));
        assert!(sim.create_mission("去月球").is_err());
        // complete the blueprints directly (construction itself is
        // covered by prefab tests); contribution skews reward
        let bids = sim.missions[0].blueprint_ids.clone();
        for (i, bid) in bids.iter().enumerate() {
            let b = sim.blueprints[*bid as usize].clone();
            sim.blueprints[*bid as usize].done = true;
            match b.structure.as_str() {
                "floor" => sim.set_terrain(b.x, b.y, Terrain::Floor),
                "stockpile" => sim.set_zone(b.x, b.y,
                    Some(ZoneKind::Stockpile)),
                st => if let Some(mat) = wall_material(st) {
                    sim.set_wall(b.x, b.y, mat);
                } else if let Some(kind) = structure_kind(st) {
                    sim.set_object(b.x, b.y, Some(kind));
                },
            }
            // pawn 0 does most of the work
            let worker = if i % 5 == 4 { 1 } else { 0 };
            sim.record_mission_contribution(*bid, worker);
        }
        sim.rooms_dirty = true;
        sim.ensure_rooms();
        let trust_before: Vec<f32> = sim.pawns.iter()
            .map(|p| p.player_trust).collect();
        sim.update_missions();
        assert_eq!(sim.missions[0].status, "completed",
            "goal judged from world state: {:?}",
            sim.mission_snapshot(0));
        assert!(sim.pawns[0].player_trust > trust_before[0]);
        assert!(sim.pawns[0].social_status
            > sim.pawns[2].social_status,
            "contributor gains more status");
        assert!(sim.pawns[0].social_influence > 0.0);
        assert!(sim.pawns.iter().skip(2)
            .any(|p| p.jealousy > 0.0),
            "unequal recognition breeds jealousy");
        assert!(sim.leader_id.is_some(), "leader elected");
        assert!(sim.pawns.iter().any(|p| p.faction.is_some()),
            "factions emerge");
        // defiance lowers commander-dialogue acceptance
        sim.pawns[2].defiance = 90.0;
        sim.pawns[2].jealousy = 80.0;
        sim.pawns[2].hunger = 90.0; sim.pawns[2].sleep = 90.0;
        sim.pawns[2].mood = 50.0; sim.pawns[2].player_trust = 0.0;
        sim.pawns[2].player_affection = 0.0;
        sim.pawns[2].x = 50; sim.pawns[2].y = 50;
        let r = sim.send_player_message(2, "請去取水補淨水")
            .unwrap();
        assert_eq!(r["accepted"], false,
            "defiant pawn refuses: {r}");
        // save/load keeps missions + social capital + hash
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut sim2 = Sim::new(1);
        sim2.load_mod_actions(WORKSHOP).unwrap();
        sim2.load_json(&saved).unwrap();
        assert_eq!(sim2.missions.len(), 1);
        assert_eq!(sim2.missions[0].status, "completed");
        assert_eq!(sim2.leader_id, sim.leader_id);
        assert_eq!(sim2.state_hash(), hash);
        // snapshot exposes mission panel data
        let snap = sim.snapshot();
        assert_eq!(snap["missions"][0]["status"], "completed");
        assert!(snap["pawns"][0]["social_status"].as_f64()
            .unwrap() > 0.0);
    }

    #[test]
    fn weather_seasonal_deterministic_effects_and_save() {
        // seasonal chances: winter snows, summer rains, summer
        // never snows (params.weather)
        let p = WeatherParams::default();
        let count = |season: &str, kind: &str| {
            let mut rng = Rng::new(1234);
            (0..2000).filter(|_| roll_weather(
                &mut rng, season, &p, 0).kind == kind).count()
        };
        assert!(count("winter", "snow") > 500,
            "winter snow is common");
        assert_eq!(count("summer", "snow"), 0,
            "summer never snows");
        assert!(count("summer", "rain") > count("winter", "rain"),
            "summer rains more than winter");
        // old params files without weather/gear groups parse
        let mut sim = Sim::new(42);
        sim.load_params("{}").unwrap();
        assert_eq!(sim.params.weather.winter_snow_chance, 0.4);
        assert_eq!(sim.params.gear.default_carry_kg, 35.0);
        sim.load_params(
            r#"{"weather": {"winter_snow_chance": 0.9}}"#).unwrap();
        assert_eq!(sim.params.weather.winter_snow_chance, 0.9);
        assert_eq!(sim.params.weather.summer_rain_chance, 0.35,
            "partial weather override keeps other defaults");
        // deterministic: same seed -> same weather sequence
        let mut a = Sim::new(42);
        let mut b = Sim::new(42);
        a.run(1200); b.run(1200);
        assert_eq!(a.weather.kind, b.weather.kind);
        assert_eq!(a.weather.precipitation, b.weather.precipitation);
        assert_eq!(a.weather.wind_speed, b.weather.wind_speed);
        assert_eq!(a.weather.next_change_tick,
                   b.weather.next_change_tick);
        assert_eq!(a.state_hash(), b.state_hash());
        // snapshot contract + temperature = season/daynight/weather
        let snap = a.snapshot();
        let w = &snap["weather"];
        assert!(WEATHER_KINDS.contains(
            &w["kind"].as_str().unwrap()));
        assert_eq!(w["temperature_c"].as_f64().unwrap() as f32,
                   a.outdoor_temp());
        let precip = w["precipitation"].as_f64().unwrap();
        assert!((0.0..=1.0).contains(&precip));
        assert!(w["wind_speed"].as_f64().unwrap() > 0.0);
        a.weather.kind = "clear".into();
        let clear_temp = a.outdoor_temp();
        a.weather.kind = "snow".into();
        assert_eq!(a.outdoor_temp(),
                   clear_temp + a.params.weather.snow_temp_delta,
            "snow cools outdoor temperature");
        // effects: crop growth, fire spread, outdoor mood
        a.weather.kind = "rain".into();
        assert!(a.weather_crop_factor() > 1.0, "rain waters crops");
        assert!(a.weather_fire_spread_factor() < 1.0,
            "rain suppresses fire spread");
        a.weather.kind = "wind".into();
        assert!(a.weather_fire_spread_factor() > 1.0,
            "wind fans fire spread");
        a.weather.kind = "rain".into();
        a.pawns[0].x = 49; a.pawns[0].y = 49; // outdoors at camp
        let (_, sources) = a.compute_mood(0);
        assert!(sources.iter().any(|(k, v)|
            k == "mood.weather" && *v == a.params.weather.rain_mood),
            "rain outdoors is a mood source: {sources:?}");
        // movement: snow outdoors slows cell steps
        let steps_in = |kind: &str| {
            let mut s = Sim::new(42);
            s.auto_l2 = false;
            s.weather.kind = kind.into();
            s.weather.next_change_tick = s.tick + 100_000;
            s.pawns[0].x = 49; s.pawns[0].y = 49;
            s.pawns[0].move_acc = 0.0;
            s.order_goto(0, 49, 30).unwrap();
            let mut steps = 0;
            let mut last = (s.pawns[0].x, s.pawns[0].y);
            for _ in 0..12 {
                s.step();
                let now = (s.pawns[0].x, s.pawns[0].y);
                if now != last { steps += 1; last = now; }
            }
            steps
        };
        let clear_steps = steps_in("clear");
        let snow_steps = steps_in("snow");
        assert!(clear_steps >= 10,
            "clear weather: a cell a tick ({clear_steps})");
        assert!(snow_steps < clear_steps,
            "snow slows movement: {snow_steps} vs {clear_steps}");
        // weather change emits an event
        let mut s = Sim::new(42);
        s.tick = 3600 * 45; // winter
        assert_eq!(s.season(), "winter");
        s.params.weather.winter_snow_chance = 1.0;
        s.weather.kind = "clear".into();
        s.weather.next_change_tick = s.tick;
        s.step();
        assert_eq!(s.weather.kind, "snow");
        assert!(s.has_event("weather_changed",
                            Some(("weather", "snow"))),
            "weather change is an event");
        // save/load roundtrips weather + hash; old save defaults
        s.weather.precipitation = 0.5;
        s.weather.wind_speed = 5.0;
        let saved = s.save_json();
        let hash = s.state_hash();
        let mut s2 = Sim::new(1);
        s2.load_json(&saved).unwrap();
        assert_eq!(s2.weather.kind, "snow");
        assert_eq!(s2.weather.precipitation, 0.5);
        assert_eq!(s2.weather.wind_speed, 5.0);
        assert_eq!(s2.state_hash(), hash);
        let mut old: serde_json::Value =
            serde_json::from_str(&saved).unwrap();
        old.as_object_mut().unwrap().remove("weather");
        for pawn in old["pawns"].as_array_mut().unwrap() {
            let o = pawn.as_object_mut().unwrap();
            o.remove("drafted");
            o.remove("medical_policy");
            o.remove("move_acc");
        }
        let mut s3 = Sim::new(1);
        s3.load_json(&old.to_string()).unwrap();
        assert_eq!(s3.weather.kind, "clear",
            "old save weather defaults to clear");
        assert!(!s3.pawns[0].drafted);
        assert_eq!(s3.pawns[0].medical_policy, "herbal");
    }

    #[test]
    fn draft_medical_policy_health_and_gear() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.load_mod_actions(WORKSHOP).unwrap();
        // health/gear contract on a healthy pawn: honest 1.0s,
        // no conditions, clothing/weapon null (no such system)
        let snap = sim.snapshot();
        let pawn = &snap["pawns"][0];
        assert_eq!(pawn["drafted"], false);
        assert_eq!(pawn["health"]["overall"], 1.0);
        assert_eq!(pawn["health"]["mobility"], 1.0);
        assert_eq!(pawn["health"]["consciousness"], 1.0);
        assert_eq!(pawn["health"]["manipulation"], 1.0);
        assert_eq!(pawn["health"]["bleeding"], 0.0);
        assert_eq!(pawn["health"]["conditions"]
            .as_array().unwrap().len(), 0);
        assert_eq!(pawn["health"]["medical_policy"], "herbal");
        assert!(pawn["gear"]["clothing"].is_null());
        assert!(pawn["gear"]["weapon"].is_null());
        assert!(pawn["gear"]["carrying"].is_null());
        assert_eq!(pawn["gear"]["carrying_count"], 0);
        assert_eq!(pawn["gear"]["load_kg"], 0.0);
        assert!(pawn["gear"]["capacity_kg"].as_f64().unwrap() > 0.0);
        // hunger/exhaustion drag health down + critical conditions
        sim.pawns[0].hunger = 5.0;
        sim.pawns[0].sleep = 5.0;
        let h = sim.pawn_health(&sim.pawns[0].clone());
        assert!(h["consciousness"].as_f64().unwrap() < 0.7);
        assert!(h["overall"].as_f64().unwrap() < 1.0);
        let kinds: Vec<&str> = h["conditions"].as_array().unwrap()
            .iter().map(|c| c["kind"].as_str().unwrap()).collect();
        assert!(kinds.contains(&"starvation")
                && kinds.contains(&"exhaustion"), "{kinds:?}");
        // gear carrying + overload mobility
        sim.pawns[0].hunger = 90.0;
        sim.pawns[0].sleep = 90.0;
        sim.pawns[0].job = Some(Job {
            action_id: "core:haul".into(), tx: 50, ty: 50,
            work_left: 0, stack_id: None, blueprint_id: None,
            bill_id: None, carrying: Some(("wood".into(), 3)),
            carrying_object: None, carrying_state: None,
            phase: 0, work_acc: 0.0, target_id: None });
        let g = sim.pawn_gear(&sim.pawns[0].clone());
        assert_eq!(g["carrying"], "wood");
        assert_eq!(g["carrying_count"], 3);
        assert_eq!(g["load_kg"], 6.0);
        sim.pawns[0].job.as_mut().unwrap().carrying =
            Some(("stone".into(), 20));
        let h = sim.pawn_health(&sim.pawns[0].clone());
        assert!(h["mobility"].as_f64().unwrap() < 1.0,
            "overloaded pawn loses mobility");
        sim.pawns[0].job = None;
        // draft via the contract command
        let r = sim.apply_pawn_cmd(&serde_json::json!(
            {"type": "draft", "pawn_id": 0, "drafted": true}))
            .unwrap();
        assert_eq!(r["drafted"], true);
        assert!(sim.pawns[0].drafted);
        assert!(sim.apply_pawn_cmd(&serde_json::json!(
            {"type": "draft", "pawn_id": 0})).is_err(),
            "drafted bool is required");
        // drafted: no autonomous job even when starving/tired and
        // the schedule says sleep; L2 intent refused
        sim.pawns[0].hunger = 10.0;
        sim.pawns[0].sleep = 10.0;
        sim.pawns[0].schedule = vec!["sleep".into(); 24];
        assert!(sim.submit_intent(Intent { pawn_id: 0,
            action_id: "core:sleep".into(),
            params: serde_json::json!({}),
            source: "l2".into() }).is_err(),
            "autonomous intent refused while drafted");
        sim.run(50);
        assert!(sim.pawns[0].job.is_none(),
            "drafted pawn stays put: {:?}",
            sim.pawns[0].job.as_ref().map(|j| &j.action_id));
        assert_eq!(sim.snapshot()["pawns"][0]["drafted"], true);
        assert!(sim.snapshot()["pawns"][0]["next_action"].is_null());
        // player goto still works, schedule does not stop it
        let (sx, sy) = (sim.pawns[0].x, sim.pawns[0].y);
        sim.order_goto(0, sx + 3, sy).unwrap();
        sim.run(20);
        assert_eq!((sim.pawns[0].x, sim.pawns[0].y), (sx + 3, sy),
            "drafted pawn follows player goto");
        assert!(sim.pawns[0].job.is_none(),
            "and then waits for orders, no autonomous sleep");
        // decision audit shows drafted
        assert!(sim.decisions.iter().any(|d|
            d.pawn_id == 0 && d.action_id == "core:draft"
            && d.drafted), "draft recorded in audit");
        assert!(sim.decisions.iter().any(|d|
            d.pawn_id == 0 && d.action_id == "core:goto"
            && d.drafted), "goto while drafted in audit");
        assert!(sim.explain_last(0).unwrap()
            .contains("drafted=true"));
        // medical policy command + validation
        sim.apply_pawn_cmd(&serde_json::json!(
            {"type": "medical_policy", "pawn_id": 0,
             "policy": "advanced"})).unwrap();
        assert_eq!(sim.snapshot()["pawns"][0]["health"]
                   ["medical_policy"], "advanced");
        assert!(sim.apply_pawn_cmd(&serde_json::json!(
            {"type": "medical_policy", "pawn_id": 0,
             "policy": "magic"})).is_err());
        // save/load preserves drafted + policy + hash
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut sim2 = Sim::new(1);
        sim2.load_mod_actions(WORKSHOP).unwrap();
        sim2.load_json(&saved).unwrap();
        assert!(sim2.pawns[0].drafted);
        assert_eq!(sim2.pawns[0].medical_policy, "advanced");
        assert_eq!(sim2.state_hash(), hash);
        // undraft resumes autonomous behaviour
        sim.apply_pawn_cmd(&serde_json::json!(
            {"type": "draft", "pawn_id": 0, "drafted": false}))
            .unwrap();
        sim.pawns[0].hunger = 90.0;
        sim.pawns[0].sleep = 10.0;
        sim.run(5);
        assert_eq!(sim.pawns[0].job.as_ref()
                   .map(|j| j.action_id.as_str()),
                   Some("core:sleep"),
            "undrafted pawn sleeps autonomously again");
        // draft is in the command log: replay reproduces it
        let mut s = Sim::new(7);
        s.load_mod_actions(WORKSHOP).unwrap();
        s.run(200);
        s.set_drafted(0, true).unwrap();
        let (gx, gy) = (s.pawns[0].x + 2, s.pawns[0].y);
        if s.walkable_at(gx, gy) {
            let _ = s.order_goto(0, gx, gy);
        }
        s.run(100);
        let total = s.tick - 1050;
        let replayed = replay(7, &[WORKSHOP], &s.log.clone(),
                              total).unwrap();
        assert!(replayed.pawns[0].drafted,
            "replay reproduces draft from the command log");
        assert_eq!(s.state_hash(), replayed.state_hash());
    }

    #[test]
    fn medical_treatment_consumes_medicine_and_bed_rest() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.spawn_item("medicine", 2, 50, 50);
        sim.pawns[0].hunger = 95.0; sim.pawns[0].sleep = 95.0;
        sim.inflict_condition(0, "injury", 0.6, "test");
        assert!(sim.needs_bed_rest(&sim.pawns[0].clone()));
        assert_eq!(sim.utility_choice(&sim.pawns[0].clone())
            .as_deref(), Some("core:sleep"),
            "severe patient rests instead of working");
        let snap = sim.snapshot();
        assert_eq!(snap["pawns"][0]["health"]["conditions"][0]
            ["kind"], "injury");
        assert!(snap["pawns"][0]["health"]["bleeding"]
            .as_f64().unwrap() > 0.0);
        sim.run(500);
        let treated = sim.pawns[0].conditions.iter()
            .any(|c| c.treated_quality.is_some())
            || sim.pawns[0].conditions.is_empty();
        assert!(treated, "doctor treated the patient: {:?}",
            sim.pawns[0].conditions);
        assert!(sim.stock_of("medicine") < 2
            || sim.pawns.iter().any(|p| p.job.as_ref()
                .map_or(false, |j| j.carrying.as_ref()
                    .map_or(false, |c| c.0 == "medicine"))),
            "medicine consumed by treatment");
        assert!(sim.has_event("condition_treated", None)
            || sim.pawns[0].conditions.is_empty());
    }

    #[test]
    fn skill_xp_passion_levelup_and_decay() {
        let mut sim = Sim::new(42);
        for i in 0..2 {
            let a = sim.pawns[i].attr.as_mut().unwrap();
            a.skills.get_mut("construction").unwrap().level = 1;
            a.skills.get_mut("construction").unwrap().xp = 0.0;
        }
        sim.pawns[0].attr.as_mut().unwrap()
            .skills.get_mut("construction").unwrap().passion = 0;
        sim.pawns[1].attr.as_mut().unwrap()
            .skills.get_mut("construction").unwrap().passion = 2;
        sim.gain_skill_xp(0, "construction", 100);
        sim.gain_skill_xp(1, "construction", 100);
        let xp0 = sim.pawns[0].attr.as_ref().unwrap()
            .skills["construction"].xp;
        let xp1 = sim.pawns[1].attr.as_ref().unwrap()
            .skills["construction"].xp;
        assert!(xp1 > xp0 * 2.0, "passion multiplies XP {xp0} {xp1}");
        // enough XP levels up and carries the remainder
        sim.gain_skill_xp(0, "construction", 100_000);
        let sk = &sim.pawns[0].attr.as_ref().unwrap()
            .skills["construction"];
        assert!(sk.level > 1 && sk.level <= 20);
        assert!(sim.has_event("skill_level_up", None));
        let before = sk.xp;
        sim.decay_skill_xp_daily();
        let after = sim.pawns[0].attr.as_ref().unwrap()
            .skills["construction"].xp;
        assert!(after < before || before == 0.0,
            "daily decay {before} -> {after}");
        let snap = sim.snapshot();
        assert!(snap["pawns"][0]["skills"]["construction"]
            ["xp_progress"].as_f64().is_some());
    }

    #[test]
    fn animals_tame_product_and_pet() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        assert_eq!(sim.animals.len(), 26);
        for sp in ["rabbit", "chicken", "fox", "deer", "goat"] {
            assert!(sim.animals.iter().any(|a| a.species == sp),
                "species {sp} spawned");
        }
        // teleport a chicken beside camp, designate taming
        let ci = sim.animals.iter()
            .position(|a| a.species == "chicken").unwrap();
        sim.animals[ci].x = 49; sim.animals[ci].y = 51;
        let cid = sim.animals[ci].id;
        sim.pawns[1].attr.as_mut().unwrap()
            .skills.get_mut("social").unwrap().level = 20;
        sim.apply_animal_cmd(&serde_json::json!(
            {"op": "designate_tame", "animal_id": cid})).unwrap();
        sim.run(900);
        let chicken = sim.animals.iter()
            .find(|a| a.id == cid).unwrap().clone();
        assert!(chicken.tamed || chicken.tame_progress > 0.0,
            "taming progressed: {chicken:?}");
        // livestock product: force a tamed chicken due now
        let ci = sim.animals.iter()
            .position(|a| a.id == cid).unwrap();
        sim.animals[ci].tamed = true;
        sim.animals[ci].tame_designated = false;
        sim.animals[ci].owner_id = Some(1);
        sim.animals[ci].next_product_tick = sim.tick;
        let eggs_before = sim.stock_of("egg");
        sim.run(3);
        assert!(sim.stock_of("egg") > eggs_before,
            "chicken produced eggs");
        // pet snapshot flag for rabbit
        let ri = sim.animals.iter()
            .position(|a| a.species == "rabbit").unwrap();
        sim.animals[ri].tamed = true;
        sim.animals[ri].owner_id = Some(0);
        let snap = sim.snapshot();
        assert!(snap["animals"].as_array().unwrap().iter()
            .any(|a| a["species"] == "rabbit" && a["pet"] == true));
    }

    #[test]
    fn trade_caravan_battery_settlement() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.spawn_item("standard_battery", 30, 50, 50);
        sim.spawn_item("wood", 10, 50, 50);
        sim.next_caravan_tick = sim.tick;
        sim.run(2);
        assert!(sim.caravan.is_some(), "caravan arrived");
        let snap = sim.snapshot();
        assert!(snap["trade"]["caravan"]["prices"]["medicine"]
            ["buy"].as_f64().unwrap() > 0.0);
        let batteries_before = sim.stock_of("standard_battery");
        let r = sim.apply_trade_cmd(&serde_json::json!(
            {"op": "buy", "item": "medicine", "amount": 1}))
            .unwrap();
        assert!(r["batteries"].as_i64().unwrap() > 0);
        assert_eq!(sim.stock_of("medicine"), 1);
        assert!(sim.stock_of("standard_battery")
            < batteries_before);
        let wood_before = sim.stock_of("wood");
        sim.apply_trade_cmd(&serde_json::json!(
            {"op": "sell", "item": "wood", "amount": 5})).unwrap();
        assert_eq!(sim.stock_of("wood"), wood_before - 5);
        assert!(sim.apply_trade_cmd(&serde_json::json!(
            {"op": "buy", "item": "standard_battery",
             "amount": 1})).is_err(),
            "currency itself is not tradable");
        assert!(sim.apply_trade_cmd(&serde_json::json!(
            {"op": "buy", "item": "medicine", "amount": 999}))
            .is_err(), "caravan stock is finite");
    }

    #[test]
    fn faction_demand_accept_refuse_and_save_roundtrip() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        for p in sim.pawns.iter_mut() {
            p.faction = Some("autonomists".into());
            p.jealousy = 60.0; p.defiance = 40.0;
        }
        sim.last_faction_demand_tick = 0;
        sim.tick = 7200;
        sim.tick_faction_demands();
        assert_eq!(sim.faction_demands.len(), 1,
            "grievance produced a demand");
        let id = sim.faction_demands[0].id;
        sim.apply_faction_cmd(&serde_json::json!(
            {"op": "accept", "demand_id": id})).unwrap();
        assert!(matches!(sim.faction_demands[0].status.as_str(),
            "accepted" | "fulfilled"),
            "accept recorded (recognition fulfils immediately)");
        // recognition demand is met by acceptance itself
        sim.tick_faction_demands();
        if sim.faction_demands[0].kind == "recognition" {
            assert_eq!(sim.faction_demands[0].status, "fulfilled");
        }
        // refuse path on a fresh demand
        sim.faction_demands.clear();
        sim.last_faction_demand_tick = 0;
        sim.tick += 7200;
        for p in sim.pawns.iter_mut() { p.jealousy = 80.0; }
        sim.tick_faction_demands();
        assert_eq!(sim.faction_demands.len(), 1);
        let id = sim.faction_demands[0].id;
        let defiance_before = sim.pawns[0].defiance;
        sim.apply_faction_cmd(&serde_json::json!(
            {"op": "refuse", "demand_id": id})).unwrap();
        assert_eq!(sim.faction_demands[0].status, "refused");
        assert!(sim.pawns[0].defiance > defiance_before,
            "refusal raises defiance");
        // save/load keeps new systems + hash
        sim.inflict_condition(0, "illness", 0.5, "test");
        sim.next_caravan_tick = sim.tick;
        sim.tick_trade();
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut loaded = Sim::new(99);
        loaded.load_json(&saved).unwrap();
        assert_eq!(loaded.animals.len(), sim.animals.len());
        assert_eq!(loaded.faction_demands.len(), 1);
        assert!(loaded.caravan.is_some());
        assert_eq!(loaded.pawns[0].conditions.len(), 1);
        assert_eq!(loaded.state_hash(), hash,
            "hash survives save/load with new systems");
    }


    #[test]
    fn egg_milk_wool_food_and_textile_chain() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        // egg/milk/meat/cheese are edible under the right diets
        let veg = sim.edible_items(&sim.pawns[0].clone());
        assert!(veg.contains(&"egg") || veg.contains(&"meal"));
        sim.spawn_item("egg", 6, 50, 50);
        sim.spawn_item("milk", 4, 50, 50);
        sim.spawn_item("wool", 8, 50, 50);
        sim.run(1200);
        assert!(sim.has_event("bill_completed", None)
            || sim.stock_of("meal") > 0
            || sim.stock_of("cheese") > 0,
            "egg/milk auto-cooked into meal/cheese");
        assert!(sim.pawns.iter().any(|p| p.clothing.is_some()),
            "wool woven, tailored and worn: {:?}",
            sim.pawns.iter().map(|p| &p.clothing)
                .collect::<Vec<_>>());
        let snap = sim.snapshot();
        assert!(snap["recipes"].as_array().unwrap().iter()
            .any(|r| r["id"] == "cook_meal"));
    }

    #[test]
    fn hunt_and_slaughter_yield_meat_leather() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        // designate a wild deer for hunting
        let di = sim.animals.iter()
            .position(|a| a.species == "deer" && !a.tamed)
            .unwrap();
        let deer_id = sim.animals[di].id;
        // bring it near camp so the hunter reaches it
        sim.animals[di].x = 54; sim.animals[di].y = 50;
        sim.apply_animal_cmd(&serde_json::json!(
            {"op": "designate_hunt", "animal_id": deer_id}))
            .unwrap();
        assert!(sim.apply_animal_cmd(&serde_json::json!(
            {"op": "designate_slaughter", "animal_id": deer_id}))
            .is_err(), "wild animals are hunted, not slaughtered");
        sim.run(900);
        assert!(!sim.animals.iter().any(|a| a.id == deer_id),
            "deer hunted down");
        assert!(sim.stock_of("meat") > 0
            || sim.items.iter().any(|i| i.item == "meat"),
            "hunt yielded meat");
        // slaughter a tamed goat; pet slaughter grieves owner
        let gi = sim.animals.iter()
            .position(|a| a.species == "goat").unwrap();
        let goat_id = sim.animals[gi].id;
        sim.animals[gi].tamed = true;
        sim.animals[gi].x = 52; sim.animals[gi].y = 52;
        assert!(sim.apply_animal_cmd(&serde_json::json!(
            {"op": "designate_hunt", "animal_id": goat_id}))
            .is_err(), "tamed animals are slaughtered, not hunted");
        sim.apply_animal_cmd(&serde_json::json!(
            {"op": "designate_slaughter", "animal_id": goat_id}))
            .unwrap();
        sim.run(600);
        assert!(!sim.animals.iter().any(|a| a.id == goat_id),
            "goat slaughtered");
        assert!(sim.has_event("animal_slaughtered", None));
    }

    #[test]
    fn rescue_carries_patient_to_bed() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.inflict_condition(0, "injury", 0.9, "test");
        assert!(sim.needs_rescue(&sim.pawns[0].clone()));
        let r = sim.apply_pawn_cmd(&serde_json::json!(
            {"type": "rescue", "pawn_id": 0})).unwrap();
        assert!(r["rescuer_id"].as_u64().is_some());
        sim.run(600);
        let (px, py) = (sim.pawns[0].x, sim.pawns[0].y);
        assert!(matches!(sim.object_at(px, py),
            Some(ObjKind::Bed) | Some(ObjKind::SleepingBag)),
            "patient rests on a bed/bag at ({px},{py})");
        assert!(sim.has_event("pawn_rescued", None));
        assert!(sim.rel(0, r["rescuer_id"].as_u64().unwrap()
            as u32).trust > 0.0, "rescue builds trust");
    }

    #[test]
    fn remote_order_needs_comms_and_delivers() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.spawn_item("standard_battery", 60, 50, 50);
        // no terminal/relay yet: ordering refused
        assert!(sim.apply_trade_cmd(&serde_json::json!(
            {"op": "order", "item": "medicine", "amount": 2}))
            .is_err(), "remote order requires communications");
        sim.set_object(55, 55, Some(ObjKind::Terminal));
        sim.power_outage = false;
        let before = sim.stock_of("standard_battery");
        let r = sim.apply_trade_cmd(&serde_json::json!(
            {"op": "order", "item": "medicine", "amount": 2}))
            .unwrap();
        assert_eq!(r["comm_kind"], "terminal");
        assert!(sim.stock_of("standard_battery") < before);
        let oid = r["order_id"].as_u64().unwrap();
        // cancel refunds all but the fee
        let mid = sim.stock_of("standard_battery");
        let c = sim.apply_trade_cmd(&serde_json::json!(
            {"op": "cancel_order", "order_id": oid})).unwrap();
        assert_eq!(sim.stock_of("standard_battery"),
            mid + c["refund_batteries"].as_i64().unwrap());
        assert!(c["refund_batteries"].as_i64().unwrap()
            < r["cost_batteries"].as_i64().unwrap(), "fee kept");
        // order again and fast-forward delivery
        let r2 = sim.apply_trade_cmd(&serde_json::json!(
            {"op": "order", "item": "parts", "amount": 3}))
            .unwrap();
        let eta = r2["eta_tick"].as_u64().unwrap();
        sim.tick = eta;
        sim.tick_trade();
        assert_eq!(sim.stock_of("parts"), 5 + 3,
            "remote order delivered to stockpile");
        let snap = sim.snapshot();
        assert_eq!(snap["trade"]["comm_available"], true);
        assert!(snap["trade"]["remote_catalogue"].as_array()
            .unwrap().iter().any(|i| i["item"] == "medicine"));
    }

    #[test]
    fn leader_election_appointment_and_work_bonus() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.apply_leader_cmd(&serde_json::json!({"op": "elect"}))
            .unwrap();
        let elected = sim.leader_id.unwrap();
        let votes = sim.leader_votes();
        assert_eq!(votes.iter().map(|v| v.1).sum::<u32>(),
            sim.pawns.len() as u32, "every settler votes");
        assert_eq!(votes[0].0, elected, "top vote-getter leads");
        // appoint someone else: overrides election, costs jealousy
        let other = (0..sim.pawns.len() as u32).find(|id| *id != elected).unwrap();
        let jealousy_before: f32 = sim.pawns.iter()
            .map(|p| p.jealousy).sum();
        sim.apply_leader_cmd(&serde_json::json!(
            {"op": "appoint", "pawn_id": other})).unwrap();
        assert_eq!(sim.leader_id, Some(other));
        assert_eq!(sim.leader_mode, "appointed");
        sim.update_social_capital(true);
        assert_eq!(sim.leader_id, Some(other),
            "appointment survives daily election");
        assert!(sim.pawns.iter().map(|p| p.jealousy).sum::<f32>()
            >= jealousy_before);
        // work bonus near the leader
        let li = sim.pawns.iter()
            .position(|p| p.id == other).unwrap();
        let (lx, ly) = (sim.pawns[li].x, sim.pawns[li].y);
        let ni = (0..sim.pawns.len()).find(|i| *i != li).unwrap();
        sim.pawns[ni].x = lx; sim.pawns[ni].y = ly;
        assert!(sim.leader_work_factor(ni) > 1.0);
        assert_eq!(sim.leader_work_factor(li), 1.0);
        // clear appointment returns to election
        sim.apply_leader_cmd(&serde_json::json!(
            {"op": "clear_appointment"})).unwrap();
        assert_eq!(sim.leader_mode, "elected");
        let snap = sim.snapshot();
        assert_eq!(snap["leader"]["votes"].as_array().unwrap()
            .len(), sim.pawns.len());
    }

    #[test]
    fn irrigation_moisture_growth_and_save_roundtrip() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.spawn_item("clean_water", 30, 50, 50);
        sim.set_zone(45, 45, Some(ZoneKind::Growing));
        sim.crops.push(CropPlant { x: 45, y: 45,
            crop: "potato".into(), growth: 0.1, sown_tick: 0,
            moisture: 0.05 });
        let water_before = sim.stock_of("clean_water");
        sim.run(400);
        assert!(sim.crops[0].moisture > 0.5,
            "dry crop irrigated, moisture {}",
            sim.crops[0].moisture);
        assert!(sim.stock_of("clean_water") < water_before
            || sim.has_event("crop_irrigated", None));
        // new state survives save/load with identical hash
        sim.apply_leader_cmd(&serde_json::json!(
            {"op": "appoint", "pawn_id": 2})).unwrap();
        sim.pawns[1].clothing = Some("clothing".into());
        sim.animals[0].hunt_designated = !sim.animals[0].tamed;
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut loaded = Sim::new(99);
        loaded.load_json(&saved).unwrap();
        assert_eq!(loaded.leader_mode, "appointed");
        assert_eq!(loaded.appointed_leader_id, Some(2));
        assert_eq!(loaded.pawns[1].clothing.as_deref(),
            Some("clothing"));
        assert!((loaded.crops[0].moisture
            - sim.crops[0].moisture).abs() < 0.001);
        assert_eq!(loaded.state_hash(), hash,
            "hash survives save/load with new systems");
    }


    #[test]
    fn crop_cooking_sprinkler_and_leader_assignment() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.spawn_item("potato", 9, 50, 50);
        sim.spawn_item("rice", 6, 50, 50);
        sim.spawn_item("clean_water", 30, 50, 50);
        sim.spawn_item("parts", 4, 50, 50);
        let recipes = sim.recipe_defs_snapshot();
        assert!(recipes.as_array().unwrap().iter().any(
            |r| r["id"] == "cook_potato_meal"));
        assert!(recipes.as_array().unwrap().iter().any(
            |r| r["id"] == "cook_rice_meal"));
        // sprinkler blueprint + powered irrigation
        sim.set_zone(45, 45, Some(ZoneKind::Growing));
        sim.crops.push(CropPlant { x: 45, y: 45,
            crop: "potato".into(), growth: 0.1, sown_tick: 0,
            moisture: 0.05 });
        let bid = sim.place_blueprint("sprinkler", 46, 45)
            .unwrap();
        assert!(bid > 0 || bid == 0);
        // force-build for the irrigation assertion
        sim.set_object(46, 45, Some(ObjKind::Sprinkler));
        assert!(sim.sprinkler_active(46, 45),
            "powered sprinkler with water + dry crop is active");
        let water_before = sim.stock_of("clean_water");
        sim.tick = 1500;
        sim.tick_sprinklers();
        assert!(sim.crops[0].moisture > 0.9);
        assert!(sim.stock_of("clean_water") < water_before);
        assert!(sim.has_event("sprinkler_watered", None));
        // leader actively assigns (water/food shortage focus)
        sim.choose_tech("basic_electricity").unwrap();
        sim.apply_leader_cmd(&serde_json::json!(
            {"op": "appoint", "pawn_id": 0})).unwrap();
        sim.apply_leader_cmd(&serde_json::json!(
            {"op": "assign_now"})).unwrap();
        let snap = sim.snapshot();
        assert!(!snap["leader"]["assignments"].as_array()
            .unwrap().is_empty(),
            "leader assignment recorded in snapshot");
        assert!(sim.has_event("leader_assigned", None)
            || sim.has_event("leader_assignment_refused", None));
        // crop cooking auto-bill fires when meals are short
        sim.run(600);
        assert!(sim.bills.iter().any(|b| matches!(
            b.recipe_id.as_str(), "cook_potato_meal"
                | "cook_rice_meal" | "cook_meal"))
            || sim.stock_of("meal") > 0,
            "crop cooking ordered or cooked");
    }

    #[test]
    fn prosthetic_install_and_story_events() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.spawn_item("prosthetic_leg", 1, 50, 50);
        sim.pawns[1].conditions.push(HealthCondition {
            kind: "injury".into(), body_part: "leg".into(),
            severity: 0.6,
            bleeding: 0.0, immunity: 0.0, treated_quality: None,
            source: "test".into(), since_tick: 0 });
        let r = sim.apply_pawn_cmd(&serde_json::json!(
            {"op": "install_prosthetic", "pawn_id": 1,
             "item": "prosthetic_leg"})).unwrap();
        assert!(r["doctor_id"].is_number());
        sim.run(2000);
        assert!(sim.pawns[1].prosthetics.iter()
            .any(|i| i == "prosthetic_leg"),
            "prosthetic installed: {:?}", sim.pawns[1].prosthetics);
        assert!(sim.has_event("prosthetic_installed", None));
        // refugee accept adds a settler
        let before = sim.pawns.len();
        let id = sim.spawn_refugee();
        let snap = sim.snapshot();
        assert!(snap["incidents"].as_array().unwrap().iter()
            .any(|i| i["kind"] == "refugee"
                && i["status"] == "pending"));
        sim.apply_incident_cmd(&serde_json::json!(
            {"op": "accept_refugee", "id": id})).unwrap();
        assert_eq!(sim.pawns.len(), before + 1);
        assert!(sim.has_event("refugee_accepted", None));
        // refuse path
        let id2 = sim.spawn_refugee();
        sim.apply_incident_cmd(&serde_json::json!(
            {"op": "refuse_refugee", "id": id2})).unwrap();
        assert!(sim.has_event("refugee_refused", None));
        // old equipment failure breaks a station
        assert!(sim.fail_old_equipment());
        assert!(sim.incidents.iter().any(
            |i| i.kind == "equipment_failure"
                && i.status == "active"));
        // caravan ambush halves stock + spikes prices
        sim.spawn_caravan();
        let total_before: i64 = sim.caravan.as_ref().unwrap()
            .stock.values().sum();
        assert!(sim.caravan_ambush());
        let total_after: i64 = sim.caravan.as_ref().unwrap()
            .stock.values().sum();
        assert!(total_after < total_before);
        assert!(sim.has_event("incident_caravan_ambush", None));
    }

    #[test]
    fn expedition_launch_return_and_save() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.spawn_item("food", 10, 50, 50);
        sim.spawn_item("clean_water", 10, 50, 50);
        let food_before = sim.stock_of("food")
            + sim.stock_of("meal");
        let r = sim.apply_expedition_cmd(&serde_json::json!(
            {"op": "launch", "member_ids": [1],
             "destination": "舊車站", "seed": 7,
             "food": 2, "clean_water": 2})).unwrap();
        let id = r["id"].as_u64().unwrap() as u32;
        assert!(sim.pawns[1].away);
        assert!(sim.stock_of("food") + sim.stock_of("meal")
            < food_before, "supplies deducted");
        let snap = sim.snapshot();
        assert_eq!(snap["expeditions"].as_array().unwrap()
            .len(), 1);
        assert!(snap["maps"].as_array().unwrap().len() >= 2);
        assert_eq!(snap["pawns"][1]["away"], true);
        // away pawn gets no jobs while travelling
        sim.run(300);
        assert!(sim.pawns[1].job.is_none() || sim.pawns[1].away);
        // save/load mid-expedition keeps hash
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut loaded = Sim::new(99);
        loaded.load_json(&saved).unwrap();
        assert_eq!(loaded.state_hash(), hash);
        assert!(loaded.pawns[1].away);
        // recall + return with findings
        sim.apply_expedition_cmd(&serde_json::json!(
            {"op": "recall", "id": id})).unwrap();
        sim.run(2000);
        assert!(!sim.pawns[1].away, "member returned");
        let e = sim.expeditions.iter()
            .find(|e| e.id == id).unwrap();
        assert_eq!(e.status, "completed");
        assert!(!e.findings.is_empty());
        assert!(sim.has_event("expedition_returned", None));
        assert!(sim.maps.iter().any(
            |m| m.status == "explored"));
    }

    #[test]
    fn combat_equip_drafted_attack_chase_and_loot() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        // weapon recipes at the crafting bench: wood / planks
        let club = recipe_def("make_club").unwrap();
        assert_eq!(club.station, "crafting_bench");
        assert!(club.consumes.contains(&("wood", 2)));
        assert!(club.produces.contains(&("club", 1)));
        let bow = recipe_def("make_bow").unwrap();
        assert!(bow.consumes.contains(&("plank", 2)));
        assert!(bow.produces.contains(&("bow", 1)));
        assert!(recipe_defs().as_array().unwrap().iter()
            .any(|r| r["id"] == "make_club"));
        // craft one through a real bill
        sim.apply_bill_cmd(&serde_json::json!(
            {"op": "add", "recipe_id": "make_club",
             "mode": "count", "amount": 1})).unwrap();
        for _ in 0..2000 {
            if sim.stock_of("club") >= 1 { break; }
            sim.step();
        }
        assert!(sim.stock_of("club") >= 1,
            "club crafted into stock: {:?}", sim.stock_map());
        // equip by combat command; snapshot pawn.weapon + gear
        let before = sim.stock_of("club");
        sim.pawns[0].x = 50; sim.pawns[0].y = 50;
        sim.apply_combat_cmd(&serde_json::json!(
            {"op": "equip", "pawn_id": 0, "weapon": "club"}))
            .unwrap();
        assert_eq!(sim.stock_of("club"), before - 1);
        let snap = sim.snapshot();
        assert_eq!(snap["pawns"][0]["weapon"], "club");
        assert_eq!(snap["pawns"][0]["gear"]["weapon"], "club");
        assert_eq!(snap["pawns"][0]["weapon_detail"]["range"],
                   sim.params.combat.club_range);
        // drafted pawn auto-attacks a hostile in range and
        // kills it; loot drops as real items
        sim.set_drafted(0, true).unwrap();
        let wolf = sim.spawn_hostile("wolf", 51, 50, None);
        let snap = sim.snapshot();
        assert_eq!(snap["hostiles"].as_array().unwrap().len(), 1);
        assert_eq!(snap["hostiles"][0]["kind"], "wolf");
        assert_eq!(snap["hostiles"][0]["hp"],
                   snap["hostiles"][0]["max_hp"]);
        for _ in 0..600 {
            if !sim.hostiles.iter().any(|h| h.id == wolf) {
                break;
            }
            sim.step();
        }
        assert!(!sim.hostiles.iter().any(|h| h.id == wolf),
            "drafted club pawn killed the wolf");
        assert!(sim.has_event("hostile_killed", None));
        assert!(sim.stock_of("meat") >= 2
            && sim.stock_of("leather") >= 1,
            "wolf loot dropped: {:?}", sim.stock_map());
        // explicit attack order: drafts + chases out-of-range
        sim.pawns[1].x = 50; sim.pawns[1].y = 54;
        let wolf2 = sim.spawn_hostile("wolf", 56, 54, None);
        sim.apply_combat_cmd(&serde_json::json!(
            {"op": "attack", "pawn_id": 1,
             "hostile_id": wolf2})).unwrap();
        assert!(sim.pawns[1].drafted);
        assert_eq!(sim.pawns[1].attack_target, Some(wolf2));
        for _ in 0..200 {
            let hit = sim.hostiles.iter()
                .find(|h| h.id == wolf2)
                .map_or(true, |h| h.health < h.max_health);
            if hit { break; }
            sim.step();
        }
        let h2 = sim.hostiles.iter().find(|h| h.id == wolf2);
        assert!(h2.map_or(true, |h| h.health < h.max_health),
            "chasing pawn reached and hit the wolf");
        // unequip returns the weapon as an item
        sim.apply_combat_cmd(&serde_json::json!(
            {"op": "unequip", "pawn_id": 0})).unwrap();
        assert!(sim.pawns[0].weapon.is_none());
        assert!(sim.stock_of("club") >= 1);
        // unknown weapon / missing stock are errors, not fakes
        assert!(sim.equip_weapon(0, "laser").is_err());
        assert!(sim.equip_weapon(0, "bow").is_err());
    }

    #[test]
    fn raid_incident_spawns_hostiles_and_resolves_with_loot() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        let raid = sim.spawn_raid();
        let want = sim.params.combat.raid_wolf_count
            + sim.params.combat.raid_raider_count;
        assert_eq!(sim.hostiles.len(), want);
        assert!(sim.hostiles.iter()
            .all(|h| h.raid_id == Some(raid)));
        assert!(sim.incidents.iter().any(|i| i.id == raid
            && i.kind == "raid" && i.status == "active"));
        assert!(sim.has_event("incident_raid", None));
        let snap = sim.snapshot();
        assert_eq!(snap["hostiles"].as_array().unwrap().len(),
                   want);
        assert!(snap["incidents"].as_array().unwrap().iter()
            .any(|i| i["kind"] == "raid"));
        // hostiles move toward the colony
        let dist0: i32 = sim.hostiles.iter()
            .map(|h| (h.x - 50).abs() + (h.y - 50).abs()).sum();
        sim.run(240);
        let dist1: i32 = sim.hostiles.iter()
            .map(|h| (h.x - 50).abs() + (h.y - 50).abs()).sum();
        assert!(dist1 < dist0,
            "raid closed on camp: {dist0} -> {dist1}");
        // killing the last hostile resolves the incident and
        // the raider drops a club + standard batteries
        let ids: Vec<u32> = sim.hostiles.iter()
            .map(|h| h.id).collect();
        for id in ids { sim.damage_hostile(id, 9999.0, None); }
        assert!(sim.hostiles.is_empty());
        assert!(sim.incidents.iter().any(|i| i.id == raid
            && i.status == "resolved"));
        assert!(sim.has_event("raid_repelled", None));
        assert!(sim.stock_of("club") >= 1);
        assert!(sim.stock_of("standard_battery") >= 2);
        // save/load keeps combat state + hash
        sim.spawn_hostile("raider", 60, 60, None);
        sim.equip_weapon(0, "club").unwrap();
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut loaded = Sim::new(99);
        loaded.load_json(&saved).unwrap();
        assert_eq!(loaded.state_hash(), hash);
        assert_eq!(loaded.hostiles.len(), 1);
        assert_eq!(loaded.pawns[0].weapon.as_deref(),
                   Some("club"));
        assert_eq!(loaded.world_seed, 42);
    }

    #[test]
    fn combat_damage_body_part_bleeding_and_downed() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.damage_pawn_combat(0, 30.0, "wolf", 99);
        let cond = &sim.pawns[0].conditions[0];
        assert_eq!(cond.kind, "injury");
        assert!(BODY_PARTS.contains(&cond.body_part.as_str()),
            "body_part: {}", cond.body_part);
        assert!(cond.bleeding > 0.0, "bleeding: {}", cond.bleeding);
        assert!((cond.severity - 0.30).abs() < 0.01);
        let snap = sim.snapshot();
        assert_eq!(snap["pawns"][0]["health"]["conditions"][0]
            ["body_part"], cond.body_part.as_str());
        assert!(snap["pawns"][0]["health"]["bleeding"]
            .as_f64().unwrap() > 0.0);
        assert_eq!(snap["pawns"][0]["downed"], false);
        // a heavy hit downs the pawn: job dropped, undrafted
        sim.set_drafted(0, true).unwrap();
        sim.params.combat.severity_per_damage = 0.02;
        sim.damage_pawn_combat(0, 40.0, "raider", 100);
        assert!(sim.pawn_downed(&sim.pawns[0]));
        assert!(!sim.pawns[0].drafted);
        assert!(sim.pawns[0].job.is_none());
        assert!(sim.has_event("pawn_downed", None));
        assert_eq!(sim.snapshot()["pawns"][0]["downed"], true);
        // a live wolf bites a standing settler (hostile attack)
        sim.pawns[1].x = 20; sim.pawns[1].y = 20;
        sim.pawns[2].x = 50; sim.pawns[2].y = 50;
        sim.spawn_hostile("wolf", 51, 50, None);
        // short window: before a doctor can tend it away
        sim.run(30);
        assert!(sim.has_event("pawn_hit", None));
        assert!(sim.pawns[2].conditions.iter()
            .any(|c| c.kind == "injury" && c.bleeding > 0.0),
            "wolf bite left a bleeding injury: {:?}",
            sim.pawns[2].conditions);
    }

    #[test]
    fn refugee_preview_matches_accepted_pawn() {
        let mut sim = Sim::new(123); seed_stock(&mut sim);
        let id = sim.spawn_refugee();
        let snap = sim.snapshot();
        let inc = snap["incidents"].as_array().unwrap().iter()
            .find(|i| i["id"] == id).unwrap().clone();
        let pv = &inc["preview"];
        assert!(pv["name"].as_str().unwrap().len() > 0);
        assert!(pv["background"].as_str().unwrap().len() > 0);
        assert_eq!(pv["species"], "Human");
        assert_eq!(pv["skills"].as_object().unwrap().len(), 12);
        for skill in SKILLS {
            assert!(pv["skills"][skill]["level"].is_number(),
                "preview skill {skill}");
        }
        assert!(pv["traits"].is_array());
        assert!(pv["personality"].as_str().unwrap().len() > 0);
        // deterministic: same seed -> same preview
        let mut sim2 = Sim::new(123);
        let id2 = sim2.spawn_refugee();
        let pv2 = sim2.incidents.iter()
            .find(|i| i.id == id2).unwrap().preview.clone()
            .unwrap();
        let pv1 = sim.incidents.iter()
            .find(|i| i.id == id).unwrap().preview.clone()
            .unwrap();
        assert_eq!(pv1.name, pv2.name);
        assert_eq!(pv1.background, pv2.background);
        assert_eq!(pv1.traits, pv2.traits);
        for skill in SKILLS {
            assert_eq!(pv1.skills[skill].level,
                       pv2.skills[skill].level);
            assert_eq!(pv1.skills[skill].passion,
                       pv2.skills[skill].passion);
        }
        // accept builds the pawn from the same preview
        let before = sim.pawns.len();
        sim.apply_incident_cmd(&serde_json::json!(
            {"op": "accept_refugee", "id": id})).unwrap();
        assert_eq!(sim.pawns.len(), before + 1);
        let p = sim.pawns.last().unwrap();
        assert_eq!(p.name, pv1.name);
        let attr = p.attr.as_ref().unwrap();
        assert_eq!(attr.background, pv1.background);
        assert_eq!(attr.traits, pv1.traits);
        assert_eq!(attr.age, pv1.age);
        assert_eq!(attr.personality.extraversion,
                   pv1.personality_scores.extraversion);
        assert_eq!(attr.personality.bravery,
                   pv1.personality_scores.bravery);
        for skill in SKILLS {
            assert_eq!(attr.skills[skill].level,
                       pv1.skills[skill].level, "skill {skill}");
            assert_eq!(attr.skills[skill].passion,
                       pv1.skills[skill].passion);
        }
    }

    #[test]
    fn expedition_map_preview_deterministic_party_moves() {
        let mut sim = Sim::new(42); seed_stock(&mut sim);
        sim.spawn_item("food", 10, 50, 50);
        sim.spawn_item("clean_water", 10, 50, 50);
        let r = sim.apply_expedition_cmd(&serde_json::json!(
            {"op": "launch", "member_ids": [1],
             "destination": "舊車站", "seed": 7,
             "food": 2, "clean_water": 2})).unwrap();
        let id = r["id"].as_u64().unwrap() as u32;
        let snap = sim.snapshot();
        let mp = &snap["expeditions"][0]["map_preview"];
        assert_eq!(mp["w"], 40);
        assert_eq!(mp["h"], 40);
        assert_eq!(mp["terrain"].as_array().unwrap().len(),
                   1600);
        let resources = mp["resources"].as_array().unwrap();
        assert!(!resources.is_empty());
        for res in resources {
            assert!(res["x"].as_i64().unwrap() >= 0
                && res["x"].as_i64().unwrap() < 40);
            assert!(res["y"].as_i64().unwrap() >= 0
                && res["y"].as_i64().unwrap() < 40);
            assert!(res["kind"].as_str().unwrap().len() > 0);
        }
        let party0 = mp["party"]["x"].as_i64().unwrap();
        let terrain0 = mp["terrain"].clone();
        let resources0 = mp["resources"].clone();
        // same expedition seed -> identical preview terrain
        let mut sim2 = Sim::new(42); seed_stock(&mut sim2);
        sim2.spawn_item("food", 10, 50, 50);
        sim2.spawn_item("clean_water", 10, 50, 50);
        sim2.apply_expedition_cmd(&serde_json::json!(
            {"op": "launch", "member_ids": [1],
             "destination": "舊車站", "seed": 7,
             "food": 2, "clean_water": 2})).unwrap();
        let mp2 = sim2.snapshot()["expeditions"][0]
            ["map_preview"].clone();
        assert_eq!(mp2["terrain"], terrain0);
        assert_eq!(mp2["resources"], resources0);
        // progress advances the party across the preview
        sim.run(450);
        let mp = sim.snapshot()["expeditions"][0]
            ["map_preview"].clone();
        assert!(mp["party"]["x"].as_i64().unwrap() > party0,
            "party advanced: {party0} -> {}",
            mp["party"]["x"]);
        assert_eq!(mp["terrain"], terrain0);
        // save/load reproduces preview + hash
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut loaded = Sim::new(99);
        loaded.load_json(&saved).unwrap();
        assert_eq!(loaded.state_hash(), hash);
        assert_eq!(loaded.snapshot()["expeditions"][0]
            ["map_preview"]["terrain"], terrain0);
        // recall walks the party back from its anchor
        let anchor_x = mp["party"]["x"].as_i64().unwrap();
        sim.apply_expedition_cmd(&serde_json::json!(
            {"op": "recall", "id": id})).unwrap();
        sim.run(225);
        let back_x = sim.snapshot()["expeditions"][0]
            ["map_preview"]["party"]["x"].as_i64().unwrap();
        assert!(back_x < anchor_x,
            "party returning: {anchor_x} -> {back_x}");
    }

    #[test]
    fn seed_share_code_roundtrip_import_and_old_save() {
        let code = seed_share_code(42);
        assert!(code.starts_with("NUWA1-42-"), "{code}");
        assert_eq!(parse_seed_share_code(&code).unwrap(), 42);
        assert!(validate_seed_share_code(&code));
        // tampered checksum / plain seed / junk are rejected
        let mut bad = code.clone();
        bad.replace_range(bad.len() - 1..,
            if code.ends_with('0') { "1" } else { "0" });
        assert!(parse_seed_share_code(&bad).is_err());
        assert!(!validate_seed_share_code("42"));
        assert!(!validate_seed_share_code("NUWA1-42-zzzz"));
        assert!(!validate_seed_share_code("NUWA2-42-0000"));
        // snapshot + export/import contract
        let mut sim = Sim::new(777);
        let snap = sim.snapshot();
        assert_eq!(snap["world_seed"], 777);
        assert_eq!(parse_seed_share_code(
            snap["share_code"].as_str().unwrap()).unwrap(), 777);
        let out = sim.apply_seed_cmd(&serde_json::json!(
            {"op": "export"})).unwrap();
        assert_eq!(out["world_seed"], 777);
        let out = sim.apply_seed_cmd(&serde_json::json!(
            {"op": "import", "code": code})).unwrap();
        assert_eq!(out["world_seed"], 42);
        assert_eq!(out["new_game_required"], true);
        assert_eq!(sim.world_seed, 777,
            "core import does not mutate; host new-games");
        let out = sim.apply_seed_cmd(&serde_json::json!(
            {"op": "validate", "code": "nope"})).unwrap();
        assert_eq!(out["valid"], false);
        assert!(sim.apply_seed_cmd(&serde_json::json!(
            {"op": "import", "code": "nope"})).is_err());
        // save/load preserves seed + hash
        sim.damage_pawn_combat(0, 10.0, "wolf", 1);
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut loaded = Sim::new(999);
        loaded.load_json(&saved).unwrap();
        assert_eq!(loaded.world_seed, 777);
        assert_eq!(loaded.state_hash(), hash);
        // old save: strip every new field, still loads with
        // seed recovered from the home map
        let mut v: serde_json::Value =
            serde_json::from_str(&saved).unwrap();
        for k in ["world_seed", "hostiles", "next_hostile_id",
                  "next_raid_tick", "raid_seq", "tutorial"] {
            v.as_object_mut().unwrap().remove(k);
        }
        for p in v["pawns"].as_array_mut().unwrap() {
            for k in ["weapon", "attack_target",
                      "next_attack_tick"] {
                p.as_object_mut().unwrap().remove(k);
            }
            for c in p["conditions"].as_array_mut().unwrap() {
                c.as_object_mut().unwrap().remove("body_part");
            }
        }
        for i in v["incidents"].as_array_mut().unwrap() {
            i.as_object_mut().unwrap().remove("preview");
        }
        let mut old = Sim::new(1);
        old.load_json(&v.to_string()).unwrap();
        assert_eq!(old.world_seed, 777);
        assert!(old.hostiles.is_empty());
        assert!(old.pawns[0].weapon.is_none());
        assert_eq!(old.pawns[0].conditions[0].body_part,
                   "torso");
        let snap = old.snapshot();
        assert_eq!(snap["tutorial"]["current"], 0);
        assert!(validate_seed_share_code(
            snap["share_code"].as_str().unwrap()));
    }

    #[test]
    fn tutorial_events_skip_reset_and_save() {
        let mut sim = Sim::new(7); seed_stock(&mut sim);
        let snap = sim.snapshot();
        let tut = &snap["tutorial"];
        assert_eq!(tut["steps"].as_array().unwrap().len(), 4);
        assert_eq!(tut["steps"][0]["id"], "chop");
        assert_eq!(tut["steps"][0]["text_key"], "tutorial.chop");
        assert_eq!(tut["steps"][0]["done"], false);
        assert_eq!(tut["current"], 0);
        assert_eq!(tut["done_all"], false);
        // blueprint placement completes its step on the next tick
        sim.place_blueprint("wall", 20, 20).unwrap();
        sim.run(1);
        let tut = sim.snapshot()["tutorial"].clone();
        assert_eq!(tut["steps"][1]["done"], true,
            "blueprint step done: {tut}");
        assert_eq!(tut["current"], 0);
        // remaining step events complete the tutorial
        sim.emit("action_completed", Some(0),
            &[("action", "core:chop".into())]);
        sim.emit("structure_completed", Some(0),
            &[("structure", "wall".into())]);
        sim.emit("action_completed", Some(0),
            &[("action", "core:socialize".into())]);
        sim.run(1);
        let tut = sim.snapshot()["tutorial"].clone();
        assert_eq!(tut["done_all"], true);
        assert_eq!(tut["current"], 4);
        assert!(sim.has_event("tutorial_completed", None));
        // reset re-arms and does not count past events
        let out = sim.apply_tutorial_cmd(&serde_json::json!(
            {"op": "reset"})).unwrap();
        assert_eq!(out["current"], 0);
        assert_eq!(out["done_all"], false);
        sim.run(5);
        assert_eq!(sim.snapshot()["tutorial"]["current"], 0);
        // skip ends it; state survives save/load with hash
        let out = sim.apply_tutorial_cmd(&serde_json::json!(
            {"op": "skip"})).unwrap();
        assert_eq!(out["done_all"], true);
        assert_eq!(out["skipped"], true);
        let saved = sim.save_json();
        let hash = sim.state_hash();
        let mut loaded = Sim::new(99);
        loaded.load_json(&saved).unwrap();
        assert_eq!(loaded.state_hash(), hash);
        assert_eq!(loaded.snapshot()["tutorial"]["skipped"],
                   true);
        // after reset in the loaded sim, events advance again
        loaded.apply_tutorial_cmd(&serde_json::json!(
            {"op": "reset"})).unwrap();
        loaded.place_blueprint("wall", 22, 22).unwrap();
        loaded.run(1);
        assert_eq!(loaded.snapshot()["tutorial"]["steps"][1]
            ["done"], true);
        // saving between an event and the next tick keeps the
        // pending tutorial progress through load
        let mut sim3 = Sim::new(7); seed_stock(&mut sim3);
        sim3.place_blueprint("wall", 20, 20).unwrap();
        let saved3 = sim3.save_json();
        let mut loaded3 = Sim::new(99);
        loaded3.load_json(&saved3).unwrap();
        loaded3.run(1);
        assert_eq!(loaded3.snapshot()["tutorial"]["steps"][1]
            ["done"], true);
        assert!(sim.apply_tutorial_cmd(&serde_json::json!(
            {"op": "bogus"})).is_err());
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
                last_speech: None, last_topic: String::new(), last_chat_tick: 0, player_affection: 0.0, player_trust: 0.0, social_focus: None, focus_since: 0, last_focus_switch: 0, mood_sources: vec![], sleep_thought: None, social_status: 0.0, social_influence: 0.0, jealousy: 0.0, defiance: 0.0, faction: None, mission_thought: None, drafted: false, medical_policy: default_medical_policy(), move_acc: 0.0, conditions: vec![], clothing: None, prosthetics: vec![], away: false, expedition_id: None, leader_assignment: None, weapon: None, attack_target: None, next_attack_tick: 0,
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
        // event autosave: milestones worth not losing
        if self.save_settings.autosave == "event"
            && matches!(kind, "structure_completed" | "tech_unlocked"
                        | "pawn_starved") {
            self.autosave_due = true;
        }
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
                "weather" | "previous_weather" =>
                    Some(format!("weather.{v}")),
                "policy" =>
                    Some(format!("medical_policy.{v}")),
                "source" => Some(format!("decision.{v}")),
                "kind" => Some(format!("hostile.{v}")),
                "body_part" => Some(format!("body_part.{v}")),
                "condition" => Some(format!("condition.{v}")),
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
    /// Was the pawn drafted (徵召) when this was decided? Draft /
    /// undraft themselves are recorded as player decisions, so the
    /// audit trail shows drafted state around every order.
    #[serde(default)] pub drafted: bool,
}

impl Sim {
    pub fn decisions_for(&self, pawn_id: u32) -> Vec<&DecisionRecord> {
        self.decisions.iter().filter(|d| d.pawn_id == pawn_id).collect()
    }
    pub fn explain_last(&self, pawn_id: u32) -> Option<String> {
        self.decisions.iter().rev().find(|d| d.pawn_id == pawn_id).map(|d| {
            format!("tick {} {} chose {} via {} ({}) hunger={:.0} sleep={:.0} mood={:.0} direction={} drafted={}",
                d.tick, self.pawns[pawn_id as usize].name, d.action_id, d.decided_by,
                self.locale.tr(&d.reason_key), d.hunger, d.sleep, d.mood,
                d.direction_goal.as_deref().unwrap_or("-"), d.drafted)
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
            "workbench" => m(&[("plank", 6)]),
            "research_bench" => m(&[("plank", 6)]),
            "stove" => m(&[("plank", 4)]),
            "crafting_bench" => m(&[("plank", 6)]),
            "sleeping_bag" => m(&[("plank", 1)]),
            "solar_panel" => m(&[("parts", 3), ("steel", 2)]),
            "wind_turbine" => m(&[("parts", 2), ("steel", 2), ("plank", 2)]),
            "wood_generator" => m(&[("parts", 3), ("steel", 2), ("plank", 2)]),
            "battery" => m(&[("parts", 2), ("steel", 1)]),
            "relay" => m(&[("parts", 2), ("steel", 1)]),
            "sprinkler" => m(&[("parts", 2), ("plank", 2)]),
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
        "sleeping_bag" => m(&[("plank", 1)]),
        "table" => m(&[("plank", 3)]),
        "chair" => m(&[("plank", 1)]),
        "lamp" => m(&[("plank", 2)]),
        "heater" => m(&[("plank", 3)]),
        "water_tank" => m(&[("plank", 3)]),
        // well: stone-block lining + plank cover/frame (Hu 2026-12-29)
        "well" => m(&[("stone_block", 4), ("plank", 2)]),
        "solar_panel" => m(&[("parts", 3), ("steel", 2)]),
        "wind_turbine" => m(&[("parts", 2), ("steel", 2), ("plank", 2)]),
        "wood_generator" => m(&[("parts", 3), ("steel", 2), ("plank", 2)]),
        "battery" => m(&[("parts", 2), ("steel", 1)]),
        "relay" => m(&[("parts", 2), ("steel", 1)]),
        "sprinkler" => m(&[("parts", 2), ("plank", 2)]),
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
        "bed" => 80, "sleeping_bag" => 30, "heater" => 80, "water_tank" => 80, "stove" => 80,
        "well" => 120,
        "solar_panel" | "battery" | "relay" | "sprinkler" => 100,
        "wind_turbine" | "wood_generator" => 140,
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
    "bed", "sleeping_bag", "table", "chair", "lamp", "heater", "water_tank", "well",
    "solar_panel", "wind_turbine", "wood_generator", "battery", "relay", "sprinkler",
    "stockpile", "growing"];
pub fn structure_kind(structure: &str) -> Option<ObjKind> {
    match structure {
        "wall" | "wall_wood" | "wall_stone" | "wall_metal" => Some(ObjKind::Wall),
        "bed" => Some(ObjKind::Bed),
        "sleeping_bag" => Some(ObjKind::SleepingBag),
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
        "solar_panel" => Some(ObjKind::SolarPanel),
        "wind_turbine" => Some(ObjKind::WindTurbine),
        "wood_generator" => Some(ObjKind::WoodGenerator),
        "battery" => Some(ObjKind::Battery),
        "relay" => Some(ObjKind::Relay),
        "sprinkler" => Some(ObjKind::Sprinkler),
        _ => None,
    }
}
pub fn kind_structure(kind: ObjKind) -> &'static str {
    match kind {
        ObjKind::Tree => "tree", ObjKind::BerryBush => "berry_bush",
        ObjKind::Wall => "wall",
        ObjKind::Bed => "bed", ObjKind::SleepingBag => "sleeping_bag",
        ObjKind::Workbench => "workbench",
        ObjKind::ResearchBench => "research_bench",
        ObjKind::Stove => "stove",
        ObjKind::CraftingBench => "crafting_bench",
        ObjKind::Terminal => "terminal", ObjKind::Door => "door",
        ObjKind::Table => "table", ObjKind::Chair => "chair",
        ObjKind::Lamp => "lamp", ObjKind::Heater => "heater",
        ObjKind::WaterTank => "water_tank",
        ObjKind::Well => "well",
        ObjKind::SolarPanel => "solar_panel",
        ObjKind::WindTurbine => "wind_turbine",
        ObjKind::WoodGenerator => "wood_generator",
        ObjKind::Battery => "battery",
        ObjKind::Relay => "relay",
        ObjKind::Sprinkler => "sprinkler",
    }
}
/// Furniture that can be relocated as-is (not trees/walls/doors).
pub fn is_movable(kind: ObjKind) -> bool {
    matches!(kind, ObjKind::Bed | ObjKind::SleepingBag | ObjKind::Workbench
        | ObjKind::ResearchBench | ObjKind::Stove
        | ObjKind::CraftingBench | ObjKind::Table
        | ObjKind::Chair | ObjKind::Lamp | ObjKind::Heater
        | ObjKind::WaterTank | ObjKind::Terminal
        | ObjKind::SolarPanel | ObjKind::WoodGenerator
        | ObjKind::Battery | ObjKind::Relay
        | ObjKind::Sprinkler)
}
/// Single-blueprint catalogue for clients (Architect menu + costs);
/// the client renders this instead of carrying its own price list.
/// Architect menu category (RimWorld Architect tabs).
pub fn blueprint_category(structure: &str) -> &'static str {
    match structure {
        "wall_wood" | "wall_stone" | "wall_metal" | "door"
        | "floor" | "road" => "structure",
        "bed" | "sleeping_bag" | "table" | "chair" => "furniture",
        "workbench" | "research_bench" | "stove" | "crafting_bench"
        | "water_tank" | "well" | "sprinkler" => "production",
        "lamp" | "heater" | "terminal" | "solar_panel"
        | "wind_turbine" | "wood_generator" | "battery"
        | "relay" => "power",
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
/// Workshop prefab (Hu 2026-12-29): 9x7 enclosed workshop --
/// crafting/research/stove/workbench stations, stockpile cells,
/// lamps, heater, water tank, table+chair. Overlap rule: cells
/// already built/planned are skipped, never double-charged.
pub fn workshop_def() -> PrefabDef {
    let mut cells = vec![];
    for y in 0..7 { for x in 0..9 {
        let perimeter = x == 0 || x == 8 || y == 0 || y == 6;
        if perimeter {
            cells.push((x, y, if x == 4 && y == 6 { "door" }
                        else { "wall" }));
        } else {
            cells.push((x, y, "floor"));
        }
    }}
    cells.push((1, 1, "crafting_bench"));
    cells.push((3, 1, "research_bench"));
    cells.push((5, 1, "stove"));
    cells.push((7, 1, "workbench"));
    cells.push((1, 3, "stockpile"));
    cells.push((2, 3, "stockpile"));
    cells.push((3, 3, "stockpile"));
    cells.push((4, 3, "stockpile"));
    cells.push((6, 3, "lamp"));
    cells.push((7, 3, "water_tank"));
    cells.push((1, 5, "table"));
    cells.push((2, 5, "chair"));
    cells.push((4, 5, "heater"));
    cells.push((6, 5, "lamp"));
    PrefabDef { id: "workshop", name_key: "prefab.workshop",
        w: 9, h: 7, cells }
}
pub fn prefab_def(id: &str) -> Option<PrefabDef> {
    match id { "cabin2" => Some(cabin_def()),
        "workshop" => Some(workshop_def()), _ => None }
}
/// Prefab catalogue for clients (preview layout + total material cost).
pub fn prefab_defs() -> serde_json::Value {
    serde_json::Value::Array(["cabin2", "workshop"].iter()
        .filter_map(|id| prefab_def(id)).map(|d| {
            let mut total: BTreeMap<String, i64> = BTreeMap::new();
            for (_, _, st) in &d.cells {
                for (k, v) in blueprint_cost(st, true) {
                    *total.entry(k).or_insert(0) += v;
                }
            }
            serde_json::json!({
                "id": d.id, "name_key": d.name_key,
                "w": d.w, "h": d.h,
                "cells": d.cells.iter().map(|(x, y, st)|
                    serde_json::json!({"dx": x, "dy": y,
                        "structure": st})).collect::<Vec<_>>(),
                "total_needs": total,
            })
        }).collect())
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
        // Overlap priority (Hu 2026-12-29): a blueprint already
        // placed on this layer wins; the later one skips the cell
        // (no double charge, no overwrite) -- same skip rule as
        // existing floor/stockpile, generalised to every layer.
        if self.blueprints.iter().any(|b| !b.done && b.x == x && b.y == y
            && blueprint_layer(&b.structure) == blueprint_layer(structure)) {
            return Ok(false);
        }
        // already built: same object kind already stands here
        if let Some(kind) = structure_kind(structure) {
            if self.object_at(x, y) == Some(kind) {
                return Ok(false);
            }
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
    /// Blueprint ground clearing (Hu 2026-12-29): resources on a
    /// blueprint cell are harvested first, never vanish -- tree ->
    /// chop designation, berry bush -> gather, mineral node ->
    /// mine, loose items -> haul. Construction waits until the
    /// cell is clear; yields drop and are hauled into stock.
    pub fn designate_clearing(&mut self, x: i32, y: i32) {
        match self.object_at(x, y) {
            Some(ObjKind::Tree) => { let _ = self.designate("chop", x, y); }
            Some(ObjKind::BerryBush) => {
                // gather charges first; a depleted bush is cleared
                // by the gather completion / build gate below
                if self.object_state_at(x, y)
                    .map_or(false, |st| st.quantity > 0) {
                    let _ = self.designate("gather", x, y);
                }
            }
            _ => {}
        }
        if self.resources.iter().any(|r| r.quantity > 0
            && r.x.floor() as i32 == x && r.y.floor() as i32 == y) {
            let _ = self.designate("mine", x, y);
        }
        if self.items.iter().any(|st| st.x == x && st.y == y
            && st.count > 0)
            && self.zone_at(x, y) != Some(ZoneKind::Stockpile) {
            let _ = self.designate("haul", x, y);
        }
    }
    /// Is a blueprint cell still blocked by harvestable resources
    /// or loose items? (Delivered blueprint materials are in the
    /// blueprint record, not loose stacks, so they never block.)
    pub fn blueprint_cell_blocked(&self, x: i32, y: i32) -> bool {
        matches!(self.object_at(x, y),
            Some(ObjKind::Tree) | Some(ObjKind::BerryBush))
            || self.resources.iter().any(|r| r.quantity > 0
                && r.x.floor() as i32 == x && r.y.floor() as i32 == y)
            || (self.has_stockpile()
                && self.items.iter().any(|st| st.x == x && st.y == y
                    && st.count > 0 && st.reserved_by.is_none())
                && self.zone_at(x, y) != Some(ZoneKind::Stockpile)
                && self.blueprints.iter().any(|b| !b.done
                    && b.x == x && b.y == y
                    && blueprint_layer(&b.structure) != "zone"))
    }
    pub fn place_blueprint(&mut self, structure: &str, x: i32, y: i32) -> Result<u32, String> {
        // legacy "wall" = wood wall (old saves/tests); Architect
        // offers wall_wood/wall_stone/wall_metal explicitly
        if !BUILDABLE.contains(&structure) && structure != "wall" {
            return Err(format!("unknown structure {structure}"));
        }
        if let Some(tech) = self.required_tech_for_structure(structure) {
            if !self.unlocked_tech.contains(tech) {
                return Err(format!("locked:{tech}"));
            }
        }
        if !self.blueprint_cell_free(structure, x, y, true)? {
            // overlap / already built: earlier blueprint wins,
            // return it instead of charging again
            if let Some(b) = self.blueprints.iter()
                .find(|b| !b.done && b.x == x && b.y == y) {
                return Ok(b.id);
            }
            return Err("already there".into());
        }
        let id = self.push_blueprint(structure, x, y, None, None);
        self.designate_clearing(x, y);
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
            carrying_state: None, phase: 0, work_acc: 0.0, target_id: None });
        let p = &self.pawns[pi];
        self.decisions.push(DecisionRecord {
            tick: self.tick, pawn_id, action_id: "core:goto".into(),
            reason_key: "decision.player".into(),
            direction_goal: p.direction.as_ref().map(|d| d.goal_key.clone()),
            hunger: p.hunger, sleep: p.sleep, mood: p.mood,
            decided_by: "player".into(), ai_summary: String::new(),
            direction_influence: false, drafted: p.drafted,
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
            if !matches!(self.object_at(x, y),
                Some(ObjKind::Bed) | Some(ObjKind::SleepingBag)) {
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
        match v["type"].as_str().or_else(|| v["op"].as_str()).unwrap_or("") {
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
    /// Draft / undraft a pawn (徵召, combat precursor). Drafting
    /// cancels the current autonomous job (holds refunded/released
    /// via interrupt) and clears social focus; a current direct
    /// player order is kept. While drafted the pawn gets no L2
    /// job, no dispatch, no socialising and no schedule sleep --
    /// only player goto/prioritize/intent/queued orders move it.
    /// Recorded as a player decision + command-log intent.
    pub fn set_drafted(&mut self, pawn_id: u32, drafted: bool)
        -> Result<(), String> {
        let pi = self.pawns.iter()
            .position(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        if self.pawns[pi].drafted == drafted { return Ok(()); }
        if drafted {
            let keep_player_order = self.pawns[pi].job.as_ref()
                .map_or(false, |j| self.decisions.iter().rev()
                    .find(|d| d.pawn_id == pawn_id
                              && d.action_id == j.action_id)
                    .map_or(false, |d| d.decided_by == "player"));
            if self.pawns[pi].job.is_some() && !keep_player_order {
                if self.pawns[pi].job.as_ref()
                    .map_or(false, |j| j.carrying_object.is_some()) {
                    // drafting mid-relocation: cancel reinstalls
                    // the furniture on the spot instead of failing
                    let queue = std::mem::take(
                        &mut self.pawns[pi].job_queue);
                    let r = self.cancel_pawn_job(pawn_id);
                    if let Some(p) = self.pawns.iter_mut()
                        .find(|p| p.id == pawn_id) {
                        p.job_queue = queue;
                    }
                    r?;
                } else {
                    self.interrupt_pawn(pawn_id)?;
                }
            }
            let pi = self.pawns.iter()
                .position(|p| p.id == pawn_id).unwrap();
            self.pawns[pi].social_focus = None;
        }
        let pi = self.pawns.iter()
            .position(|p| p.id == pawn_id).unwrap();
        self.pawns[pi].drafted = drafted;
        if !drafted { self.pawns[pi].attack_target = None; }
        self.pawns[pi].move_acc = 0.0;
        self.record_decision(pawn_id,
            if drafted { "core:draft" } else { "core:undraft" },
            "player");
        self.emit(if drafted { "pawn_drafted" }
                  else { "pawn_undrafted" },
                  Some(pawn_id), &[]);
        self.log.push(LogEntry { tick: self.tick, intent: Intent {
            pawn_id, action_id: "core:draft".into(),
            params: serde_json::json!({"drafted": drafted}),
            source: "player".into() } });
        Ok(())
    }
    /// Set a pawn's medical policy: "none" | "herbal" |
    /// "advanced" (which medicine tier may be used on them once
    /// treatment exists; stored + saved + shown meanwhile).
    pub fn set_medical_policy(&mut self, pawn_id: u32,
                              policy: &str) -> Result<(), String> {
        if !MEDICAL_POLICIES.contains(&policy) {
            return Err(format!("unknown medical policy {policy}"));
        }
        let p = self.pawns.iter_mut()
            .find(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))?;
        p.medical_policy = policy.into();
        self.record_decision(pawn_id, "core:medical_policy",
                             "player");
        self.emit("medical_policy_set", Some(pawn_id),
                  &[("policy", policy.into())]);
        self.log.push(LogEntry { tick: self.tick, intent: Intent {
            pawn_id, action_id: "core:medical_policy".into(),
            params: serde_json::json!({"policy": policy}),
            source: "player".into() } });
        Ok(())
    }
    /// Shared JSON command for draft / medical policy (serve TCP,
    /// web HTTP and WASM cmd all delegate here). Contract:
    /// {"type":"draft","pawn_id":N,"drafted":bool}
    /// {"type":"medical_policy","pawn_id":N,
    ///  "policy":"none|herbal|advanced"}
    pub fn apply_pawn_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let pawn_id = v["pawn_id"].as_u64()
            .ok_or("pawn_id required")? as u32;
        match v["type"].as_str().or_else(|| v["op"].as_str()).unwrap_or("") {
            "draft" => {
                let drafted = v["drafted"].as_bool()
                    .ok_or("drafted bool required")?;
                self.set_drafted(pawn_id, drafted)?;
                Ok(serde_json::json!({"pawn_id": pawn_id,
                                      "drafted": drafted}))
            }
            "medical_policy" => {
                let policy = v["policy"].as_str()
                    .ok_or("policy required")?;
                self.set_medical_policy(pawn_id, policy)?;
                Ok(serde_json::json!({"pawn_id": pawn_id,
                                      "medical_policy": policy}))
            }
            "rescue" => {
                // pawn_id = patient; optional rescuer_id pins
                // the rescuer, otherwise auto-dispatch next tick
                let patient = self.pawns.iter()
                    .find(|p| p.id == pawn_id && p.alive).cloned()
                    .ok_or_else(|| format!(
                        "pawn {pawn_id} not available"))?;
                if !self.needs_rescue(&patient) {
                    return Err("pawn does not need rescue".into());
                }
                if self.rescue_bed_for(&patient).is_none() {
                    return Err("no free bed for rescue".into());
                }
                if let Some(rid) = v["rescuer_id"].as_u64() {
                    let pi = self.pawns.iter().position(|p|
                        p.id == rid as u32 && p.alive
                        && p.id != pawn_id)
                        .ok_or("rescuer not available")?;
                    self.release_job_holds(pi);
                    if let Some(pat) = self.pawns.iter_mut()
                        .find(|p| p.id == pawn_id) {
                        pat.job = None;
                    }
                    self.pawns[pi].job = Some(Job {
                        action_id: "core:rescue".into(),
                        tx: patient.x, ty: patient.y,
                        work_left: self.params.medical.rescue_work,
                        stack_id: None, blueprint_id: None,
                        bill_id: None, carrying: None,
                        carrying_object: None, carrying_state: None,
                        phase: 0, work_acc: 0.0,
                        target_id: Some(pawn_id) });
                    self.record_decision(rid as u32,
                        "core:rescue", "player");
                    Ok(serde_json::json!({"pawn_id": pawn_id,
                        "rescuer_id": rid, "rescue": true}))
                } else {
                    self.assign_rescue();
                    let rescuer = self.pawns.iter()
                        .find(|q| q.job.as_ref().map_or(false, |j|
                            j.action_id == "core:rescue"
                            && j.target_id == Some(pawn_id)))
                        .map(|q| q.id);
                    Ok(serde_json::json!({"pawn_id": pawn_id,
                        "rescuer_id": rescuer, "rescue": true}))
                }
            }
            "install_prosthetic" => {
                let item = v["item"].as_str()
                    .ok_or("item required")?.to_string();
                if !matches!(item.as_str(), "prosthetic_arm"
                    | "prosthetic_leg" | "neural_implant") {
                    return Err(format!("not a prosthetic {item}"));
                }
                let patient = self.pawns.iter()
                    .find(|p| p.id == pawn_id && p.alive && !p.away)
                    .cloned()
                    .ok_or_else(|| format!(
                        "pawn {pawn_id} not available"))?;
                if patient.medical_policy == "none" {
                    return Err("medical policy none".into());
                }
                if Self::has_prosthetic(&patient, &item) {
                    return Err("already installed".into());
                }
                if self.stock_of(&item) <= 0 {
                    return Err(format!("insufficient {item}"));
                }
                let doctor = self.pawns.iter().enumerate()
                    .filter(|(_, p)| p.alive && !p.away
                        && !p.drafted && p.id != pawn_id
                        && p.job.is_none()
                        && p.work_priority("medical") > 0)
                    .min_by_key(|(_, p)| (
                        p.work_priority("medical"),
                        std::cmp::Reverse(
                            p.skill_level("medical")), p.id))
                    .map(|(i, _)| i)
                    .ok_or("no doctor available")?;
                self.deduct(&item, 1);
                let pid = self.pawns[doctor].id;
                self.pawns[doctor].job = Some(Job {
                    action_id: "core:install_prosthetic".into(),
                    tx: patient.x, ty: patient.y,
                    work_left: self.params.medical.install_work,
                    stack_id: None, blueprint_id: None,
                    bill_id: None,
                    carrying: Some((item.clone(), 1)),
                    carrying_object: None, carrying_state: None,
                    phase: 0, work_acc: 0.0,
                    target_id: Some(pawn_id) });
                self.record_decision(pid,
                    "core:install_prosthetic", "player");
                Ok(serde_json::json!({"pawn_id": pawn_id,
                    "item": item, "doctor_id": pid}))
            }
            t => Err(format!("unknown pawn cmd {t}")),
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
                carrying_state: None, phase: 0, work_acc: 0.0, target_id: None }
        } else if bp.needs.iter()
            .all(|(k, v)| bp.delivered.get(k).copied().unwrap_or(0) >= *v) {
            if self.blueprint_cell_blocked(bp.x, bp.y) {
                // direct order: this pawn clears the cell first
                // (chop/gather/mine/haul), then can be re-ordered
                // to build; resources enter stock, never vanish
                self.designate_clearing(bp.x, bp.y);
                let (action, stack_id) =
                    match self.object_at(bp.x, bp.y) {
                    Some(ObjKind::Tree) => ("core:chop", None),
                    Some(ObjKind::BerryBush) => ("core:gather", None),
                    _ if self.resources.iter().any(|r|
                        r.quantity > 0
                        && r.x.floor() as i32 == bp.x
                        && r.y.floor() as i32 == bp.y) =>
                        ("core:mine", None),
                    _ => ("core:haul", self.items.iter()
                        .find(|st| st.x == bp.x && st.y == bp.y
                            && st.count > 0)
                        .map(|st| st.id)),
                };
                if let Some(sid) = stack_id {
                    if let Some(st) = self.items.iter_mut()
                        .find(|st| st.id == sid) {
                        st.reserved_by = Some(pawn_id);
                    }
                }
                let work = self.registry.get(action)
                    .map(|d| d.work_ticks).unwrap_or(25);
                self.release_job_holds(pi);
                self.pawns[pi].job = Some(Job {
                    action_id: action.into(), tx: bp.x, ty: bp.y,
                    work_left: work, stack_id,
                    blueprint_id: None, bill_id: None,
                    carrying: None, carrying_object: None,
                    carrying_state: None, phase: 0, work_acc: 0.0, target_id: None });
                return Ok(());
            }
            Job { action_id: "core:build_blueprint".into(), tx: bp.x, ty: bp.y,
                work_left: bp.work_left, stack_id: None,
                blueprint_id: Some(bp.id), bill_id: None, carrying: None,
                carrying_object: None, carrying_state: None, phase: 0,
                work_acc: 0.0, target_id: None }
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
                work_acc: 0.0, target_id: None }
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
            direction_influence: false, drafted: p.drafted,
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
            "maintain" | "repair" => self.object_at(x, y)
                .map_or(false, |k| k != ObjKind::Tree
                    && k != ObjKind::BerryBush),
            "extinguish" => self.object_state_at(x, y)
                .map_or(false, |st| st.burning),
            _ => false,
        }
    }
    /// Publish work to the whole colony (RW Orders). Returns the
    /// designation id (0 for demolish/build, stored elsewhere).
    pub fn designate(&mut self, kind: &str, x: i32, y: i32)
        -> Result<u32, String> {
        if !matches!(kind, "chop" | "gather" | "mine" | "sow" | "harvest" | "haul"
                     | "demolish" | "build" | "fetch_water"
                     | "maintain" | "repair" | "extinguish") {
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
            phase: 0, work_acc: 0.0, target_id: None };
        match d.kind.as_str() {
            "chop" => Some(base("core:chop", d.x, d.y, work("core:chop"))),
            "gather" => Some(base("core:gather", d.x, d.y,
                                  work("core:gather"))),
            "mine" => Some(base("core:mine", d.x, d.y, work("core:mine"))),
            "fetch_water" => Some(base("core:fetch_water", d.x, d.y,
                self.params.water.fetch_work)),
            "maintain" | "repair" => Some(base("core:repair_object",
                d.x, d.y, self.params.events.repair_work)),
            "extinguish" => Some(base("core:extinguish", d.x, d.y,
                self.params.events.extinguish_work)),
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
            drafted: p.drafted,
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
                "maintain" | "repair" | "extinguish" => "construction",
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
            self.designate_clearing(*cx, *cy);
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
    /// Indoor/outdoor + rooms (RW, Hu 2026-12-29): flood-fill
    /// regions enclosed by walls/doors; a region that does not
    /// touch the map edge is indoors. Purpose comes from the
    /// furniture inside (bedroom / workshop / kitchen / dining /
    /// storage / cabin) and drives mood + work-efficiency bonuses.
    /// Cached in room_map/room_infos, recomputed when objects change.
    pub fn ensure_rooms(&mut self) {
        if !self.rooms_dirty { return; }
        self.rooms_dirty = false;
        let (map, infos) = self.compute_rooms();
        self.room_map = map;
        self.room_infos = infos;
    }
    fn compute_rooms(&self) -> (Vec<i32>, Vec<RoomInfo>) {
        let mut map = vec![-1i32; (self.w * self.h) as usize];
        let mut infos: Vec<RoomInfo> = vec![];
        let enclosed = |sim: &Self, x: i32, y: i32|
            matches!(sim.object_at(x, y),
                Some(ObjKind::Wall) | Some(ObjKind::Door));
        let mut seen = vec![false; (self.w * self.h) as usize];
        for sy in 0..self.h { for sx in 0..self.w {
            if seen[self.idx(sx, sy)] || enclosed(self, sx, sy) {
                continue;
            }
            let mut stack = vec![(sx, sy)];
            seen[self.idx(sx, sy)] = true;
            let mut cells = vec![];
            let mut touches_edge = false;
            while let Some((x, y)) = stack.pop() {
                cells.push((x, y));
                if x == 0 || y == 0 || x == self.w - 1
                    || y == self.h - 1 { touches_edge = true; }
                for (dx, dy) in [(1,0),(-1,0),(0,1),(0,-1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if self.in_bounds(nx, ny)
                        && !seen[self.idx(nx, ny)]
                        && !enclosed(self, nx, ny) {
                        seen[self.idx(nx, ny)] = true;
                        stack.push((nx, ny));
                    }
                }
            }
            if touches_edge || cells.is_empty() { continue; }
            let count = |k: ObjKind| cells.iter()
                .filter(|&&(x, y)| self.object_at(x, y) == Some(k))
                .count();
            let beds = count(ObjKind::Bed)
                + count(ObjKind::SleepingBag);
            let stations = count(ObjKind::Workbench)
                + count(ObjKind::CraftingBench)
                + count(ObjKind::ResearchBench);
            let purpose = if beds >= 2 && count(ObjKind::Table) >= 1 {
                    "cabin"
                } else if beds >= 1 { "bedroom" }
                else if count(ObjKind::Stove) >= 1 { "kitchen" }
                else if stations >= 1 { "workshop" }
                else if count(ObjKind::Table) >= 1
                    && count(ObjKind::Chair) >= 1 { "dining" }
                else if cells.iter().any(|&(x, y)|
                    self.zone_at(x, y) == Some(ZoneKind::Stockpile)) {
                    "storage"
                } else { "room" };
            let id = infos.len() as i32;
            for &(x, y) in &cells { map[self.idx(x, y)] = id; }
            infos.push(RoomInfo { id,
                label_key: format!("room.{purpose}"),
                purpose: purpose.into(), cells: cells.len(),
                cx: cells.iter().map(|c| c.0).sum::<i32>() as f32
                    / cells.len() as f32,
                cy: cells.iter().map(|c| c.1).sum::<i32>() as f32
                    / cells.len() as f32,
                x: cells.iter().map(|c| c.0).min().unwrap(),
                y: cells.iter().map(|c| c.1).min().unwrap(),
                w: cells.iter().map(|c| c.0).max().unwrap()
                    - cells.iter().map(|c| c.0).min().unwrap() + 1,
                h: cells.iter().map(|c| c.1).max().unwrap()
                    - cells.iter().map(|c| c.1).min().unwrap() + 1,
                beds });
        }}
        (map, infos)
    }
    pub fn room_id_at(&self, x: i32, y: i32) -> i32 {
        if self.in_bounds(x, y) && (self.idx(x, y)) < self.room_map.len() {
            self.room_map[self.idx(x, y)]
        } else { -1 }
    }
    pub fn is_indoor(&self, x: i32, y: i32) -> bool {
        self.room_id_at(x, y) >= 0
    }
    pub fn room_at(&self, x: i32, y: i32) -> Option<&RoomInfo> {
        let id = self.room_id_at(x, y);
        if id < 0 { None } else {
            self.room_infos.iter().find(|r| r.id == id) }
    }
    /// Outdoor temperature: seasonal + day/night swing + weather
    /// delta (rain/snow/wind cool the day; params.weather).
    pub fn outdoor_temp(&self) -> f32 {
        let p = &self.params.indoor;
        let season_offset = match self.season() {
            "summer" => p.seasonal_temp_swing,
            "winter" => -p.seasonal_temp_swing,
            _ => 0.0,
        };
        p.outdoor_base_temp + season_offset
            + (self.daylight() as f32 - 0.5) * 2.0 * p.day_temp_swing
            + self.weather_temp_delta()
    }
    /// Temperature at a cell: indoors is buffered toward comfort,
    /// a heater in the room warms it further.
    pub fn temp_at(&self, x: i32, y: i32) -> f32 {
        let out = self.outdoor_temp();
        let Some(room) = self.room_at(x, y) else { return out };
        let p = &self.params.indoor;
        let comfort = (p.comfort_min + p.comfort_max) / 2.0;
        let mut t = out + (comfort - out) * p.indoor_buffer;
        let heaters = (room.y..room.y + room.h)
            .flat_map(|yy| (room.x..room.x + room.w)
                .map(move |xx| (xx, yy)))
            .filter(|&(xx, yy)| self.room_id_at(xx, yy) == room.id
                && self.object_at(xx, yy) == Some(ObjKind::Heater)
                && self.object_powered(xx, yy))
            .count();
        if heaters > 0 { t += p.heater_warmth; }
        t
    }
    /// Work-efficiency multiplier at a cell for a job action:
    /// workshop/kitchen rooms speed their work, outdoors is a
    /// little slower (RW indoor design, Hu 2026-12-29).
    pub fn work_efficiency_at(&self, x: i32, y: i32,
                              action: &str) -> f32 {
        let p = &self.params.indoor;
        match self.room_at(x, y) {
            None => p.outdoor_work_efficiency,
            Some(r) if r.purpose == "workshop"
                && matches!(action, "core:bill" | "core:research"
                    | "core:build_blueprint") =>
                p.workshop_efficiency,
            Some(r) if r.purpose == "kitchen"
                && action == "core:bill" => p.kitchen_efficiency,
            Some(_) => 1.0,
        }
    }
    pub fn rooms(&self) -> serde_json::Value {
        let (_map, infos) = self.compute_rooms();
        serde_json::Value::Array(infos.iter().map(|r|
            serde_json::json!({
                "id": r.id, "label_key": r.label_key,
                "purpose": r.purpose, "cells": r.cells,
                "beds": r.beds, "cx": r.cx, "cy": r.cy,
                "x": r.x, "y": r.y, "w": r.w, "h": r.h,
                "temp": self.temp_at(r.cx as i32, r.cy as i32),
            })).collect())
    }
    fn loose_stack(&self) -> Option<&ItemStack> {
        // A stack is haulable only if it has a destination: water
        // goes to an accepting tank first (even out of the stockpile
        // zone -- tanks are the water store), everything else to a
        // stockpile. Tools in the stockpile stay put.
        self.items.iter().find(|s| {
            if s.reserved_by.is_some() || s.count <= 0 { return false; }
            let in_stockpile =
                self.zone_at(s.x, s.y) == Some(ZoneKind::Stockpile);
            if (s.item == "raw_water" || s.item == "clean_water")
                && self.tank_space_for(&s.item) > 0 {
                return true; // into the tank, wherever it sits now
            }
            !in_stockpile && self.has_stockpile()
        })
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
        "make_medicine" => r("make_medicine", "crafting_bench", 70, None, vec![("herb", 2)], vec![("medicine", 1)]),
        "make_advanced_medicine" => r("make_advanced_medicine", "crafting_bench", 100, None, vec![("herb", 1), ("clean_water", 1), ("parts", 1)], vec![("advanced_medicine", 1)]),
        // standard battery = trade currency (ADR), distinct from
        // the storage Battery building
        "make_standard_battery" => r("make_standard_battery", "crafting_bench", 70, Some("wrench"), vec![("parts", 1), ("steel", 1)], vec![("standard_battery", 2)]),
        // animal-product chains: egg+milk -> cooked meal,
        // milk -> cheese, wool -> cloth -> clothing,
        // hunted leather -> leather clothing
        "cook_meal" => r("cook_meal", "stove", 60, Some("pot"), vec![("egg", 2), ("milk", 1)], vec![("meal", 2)]),
        "make_cheese" => r("make_cheese", "stove", 70, Some("pot"), vec![("milk", 2)], vec![("cheese", 1)]),
        "weave_cloth" => r("weave_cloth", "crafting_bench", 70, None, vec![("wool", 2)], vec![("cloth", 1)]),
        "tailor_clothing" => r("tailor_clothing", "crafting_bench", 90, None, vec![("cloth", 2)], vec![("clothing", 1)]),
        "make_leather_clothing" => r("make_leather_clothing", "crafting_bench", 90, None, vec![("leather", 2)], vec![("leather_clothing", 1)]),
        // crop cooking: potato/rice harvests become real meals
        "cook_potato_meal" => r("cook_potato_meal", "stove", 60, Some("pot"), vec![("potato", 3)], vec![("meal", 2)]),
        "cook_rice_meal" => r("cook_rice_meal", "stove", 70, Some("pot"), vec![("rice", 2), ("clean_water", 1)], vec![("meal", 3)]),
        // prosthetics / implant (義肢/植入): crafted, then
        // medically installed (core:install_prosthetic)
        "make_prosthetic_arm" => r("make_prosthetic_arm", "crafting_bench", 120, Some("wrench"), vec![("steel", 1), ("parts", 2)], vec![("prosthetic_arm", 1)]),
        "make_prosthetic_leg" => r("make_prosthetic_leg", "crafting_bench", 120, Some("wrench"), vec![("steel", 1), ("parts", 2)], vec![("prosthetic_leg", 1)]),
        "make_neural_implant" => r("make_neural_implant", "crafting_bench", 150, Some("wrench"), vec![("parts", 2), ("standard_battery", 1)], vec![("neural_implant", 1)]),
        // weapons (combat): club from wood, bow from planks+wood,
        // both at the crafting bench; equip via combat command
        "make_club" => r("make_club", "crafting_bench", 60, None, vec![("wood", 2)], vec![("club", 1)]),
        "make_bow" => r("make_bow", "crafting_bench", 90, Some("saw"), vec![("plank", 2), ("wood", 1)], vec![("bow", 1)]),
        _ => return None,
    })
}
pub fn recipe_defs() -> serde_json::Value {
    ["make_plank", "purify_water", "preserve_food", "repair_machine",
     "make_saw", "make_pot", "cut_stone_block", "smelt_steel",
     "make_medicine", "make_advanced_medicine",
         "make_standard_battery", "cook_meal", "make_cheese",
         "weave_cloth", "tailor_clothing",
         "make_leather_clothing", "cook_potato_meal",
         "cook_rice_meal", "make_prosthetic_arm",
         "make_prosthetic_leg", "make_neural_implant",
         "make_club", "make_bow"].iter().filter_map(|id| recipe_def(id)).map(|r| {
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
        if let Some(tech) = self.required_tech_for_recipe(recipe_id) {
            if !self.unlocked_tech.contains(tech) {
                return Err(format!("locked:{tech}"));
            }
        }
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
        if let Some(tech) = self.required_tech_for_recipe(&b.recipe_id) {
            if !self.unlocked_tech.contains(tech) {
                return Some(format!("locked:{tech}"));
            }
        }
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
                carrying_state: None, phase: 0, work_acc: 0.0, target_id: None });
            // attribution: if this pawn's direction chain step is
            // fetching, the dispatch IS the direction at work
            let via_direction = self.direction_chain(&self.pawns[pi])
                .map_or(false, |(step, _)| step == "core:fetch_water");
            self.record_decision(pid, "core:fetch_water",
                if via_direction { "l2_direction" } else { "l2_need" });
            need -= self.params.water.fetch_yield.max(1);
        }
    }
    /// Egg/milk/wool must not dead-end in the stockpile: surplus
    /// auto-orders cooking / cheese / weaving / tailoring, the
    /// same auto-bill rule as blueprint materials. Player bills
    /// (even suspended) cover the need and stop auto-orders.
    fn ensure_animal_product_bills(&mut self) {
        let pop = self.pawns.iter().filter(|q| q.alive).count()
            as i64;
        let naked = self.pawns.iter()
            .filter(|q| q.alive && q.clothing.is_none()).count()
            as i64;
        let mut want: Vec<(&str, i64)> = vec![];
        if self.stock_of("meal") < pop.max(1) {
            if self.stock_of("egg") >= 2
                && self.stock_of("milk") >= 1 {
                want.push(("cook_meal", 1));
            } else if self.stock_of("rice") >= 2
                && self.stock_of("clean_water")
                    > self.params.agriculture
                        .irrigation_reserve_clean_water {
                // rice cooking keeps the drinking reserve
                want.push(("cook_rice_meal", 1));
            } else if self.stock_of("potato") >= 3 {
                want.push(("cook_potato_meal", 1));
            } else if self.stock_of("milk") >= 4
                && self.stock_of("cheese") < pop.max(1) {
                want.push(("make_cheese", 1));
            }
        }
        if naked > 0 && self.stock_of("clothing")
            + self.stock_of("leather_clothing") < naked {
            if self.stock_of("cloth") >= 2 {
                want.push(("tailor_clothing", 1));
            } else if self.stock_of("wool") >= 4 {
                want.push(("weave_cloth", 1));
            }
            if self.stock_of("leather") >= 2 {
                want.push(("make_leather_clothing", 1));
            }
        }
        for (recipe_id, batches) in want {
            if self.bills.iter().any(|b| b.recipe_id == recipe_id
                && (b.suspended || b.mode == "forever"
                    || (b.mode == "count" && b.remaining >= batches)
                    || b.mode == "until")) { continue; }
            if let Some(b) = self.bills.iter_mut()
                .find(|b| b.auto && b.recipe_id == recipe_id) {
                b.remaining = b.remaining.max(batches);
            } else {
                let id = self.next_bill_id; self.next_bill_id += 1;
                self.bills.push(Bill { id,
                    recipe_id: recipe_id.into(), mode: "count".into(),
                    amount: batches, remaining: batches,
                    done_count: 0, suspended: false, auto: true });
            }
        }
    }
    /// Tailored clothing is worn, not stockpiled forever: naked
    /// settlers take one from stock (warm policy prefers leather).
    fn equip_clothing(&mut self) {
        for i in 0..self.pawns.len() {
            if !self.pawns[i].alive
                || self.pawns[i].clothing.is_some() { continue; }
            let order: [&str; 2] =
                if self.pawns[i].outfit_policy == "warm" {
                    ["leather_clothing", "clothing"]
                } else { ["clothing", "leather_clothing"] };
            if let Some(item) = order.into_iter()
                .find(|k| self.stock_of(k) > 0) {
                self.deduct(item, 1);
                self.pawns[i].clothing = Some(item.into());
                let pid = self.pawns[i].id;
                self.emit("clothing_equipped", Some(pid),
                    &[("item", item.to_string())]);
            }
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
                carrying: None, carrying_object: None, carrying_state: None, phase: 0, work_acc: 0.0, target_id: None });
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
        if let Some(kind) = self.comm_device_at(p.x, p.y) {
            return kind;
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
            + compassion * 0.15 + diligence * 0.1 - caution * 0.05
            - p.defiance * 0.35 - p.jealousy * 0.08;
        let mut refuse_reason = "";
        if matches!(kind, "request" | "promise" | "direction") {
            if (p.hunger < self.params.thresholds.hunger_eat
                || p.sleep < self.params.thresholds.sleep_rest)
                && action.as_deref() != Some("core:sleep") {
                score -= 35.0; refuse_reason = "needs";
            }
            if p.defiance >= 45.0 {
                score -= 18.0;
                if refuse_reason.is_empty() {
                    refuse_reason = "defiance";
                }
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
        // listener must be actually present (social radius):
        // never generate a line addressed to an absent pawn
        let listener_id = listener_id?;
        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
        let present = self.pawns.iter().any(|q| q.id == listener_id
            && q.alive && (q.x - px).abs() + (q.y - py).abs()
                <= self.params.needs.social_radius);
        if !present { return None; }
        let listener_id = Some(listener_id);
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
                    // listener walked away while the model thought:
                    // drop the addressed line, template stands
                    let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
                    let present = req.listener_id.map_or(false, |lid|
                        self.pawns.iter().any(|q| q.id == lid
                            && q.alive
                            && (q.x - px).abs() + (q.y - py).abs()
                                <= self.params.needs.social_radius));
                    if present {
                        self.record_speech(pi, req.listener_id,
                            &req.topic, line.clone(), "ai", model);
                    }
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

    // ---------- commander missions + social capital ----------
    // Hu 2026-12-29 plan: commander mission -> trust reward ->
    // social status/influence -> jealousy / factions / defiance /
    // conflict. Reward is ONLY settler<->commander social state
    // (trust, affection, mood, status, influence, commitment
    // fulfilment). No physical goods are created. Campaign/story
    // missions are a separate system (docs/spec.md).
    fn parse_mission_number(text: &str) -> Option<i64> {
        let mut num = String::new();
        for c in text.chars() {
            if c.is_ascii_digit() { num.push(c); }
            else if !num.is_empty() { break; }
        }
        if let Ok(n) = num.parse::<i64>() { return Some(n); }
        for (word, n) in [("十二",12),("十一",11),("十",10),
            ("九",9),("八",8),("七",7),("六",6),("五",5),
            ("四",4),("三",3),("兩",2),("二",2),("一",1)] {
            if text.contains(word) { return Some(n); }
        }
        None
    }
    pub fn parse_mission(&self, text: &str)
        -> Result<(String, i64, String), String> {
        let t = text.trim();
        if t.is_empty() { return Err("empty mission".into()); }
        let n = Self::parse_mission_number(t).unwrap_or(1)
            .clamp(1, 24);
        let lower = t.to_lowercase();
        if t.contains("工作間") || t.contains("工作室")
            || t.contains("工坊") || lower.contains("workshop") {
            Ok(("workshop".into(), n,
                format!("建造 {n} 個工作間（工作站＋儲物＋燈）")))
        } else if t.contains("水缸") || t.contains("儲水")
            || lower.contains("water tank") {
            Ok(("water_tank".into(), n,
                format!("建造 {n} 個水缸")))
        } else if t.contains("床") || lower.contains("bed") {
            Ok(("beds".into(), n, format!("建造 {n} 張床")))
        } else if t.contains("房子") || t.contains("住所")
            || t.contains("小木屋") || t.contains("可住")
            || lower.contains("house") || lower.contains("cabin") {
            // 「可住4人」: number is capacity; bare 房子 defaults 2
            let cap = if t.contains("人") || lower.contains("people")
                { n } else { n * 2 };
            Ok(("house".into(), cap,
                format!("建造可住 {cap} 人的房子")))
        } else {
            Err("無法解析任務：目前支援房子（可住N人）、工作間/工作室、水缸、床；例「建造可住4人的房子」「建造四個工作間的工作室」".into())
        }
    }
    fn mission_candidates(&self) -> Vec<(i32, i32)> {
        let mut out = vec![];
        for y in (30..=66).step_by(4) {
            for x in (34..=70).step_by(4) {
                out.push((x, y));
            }
        }
        out.sort_by_key(|&(x, y): &(i32, i32)| {
            let d: i32 = (x - 50).abs() + (y - 50).abs();
            // prefer near camp but not on top of it
            if d < 8 { d + 100 } else { d }
        });
        out
    }
    fn place_mission_prefab(&mut self, prefab: &str,
        mission: &mut Mission) -> Result<(), String> {
        for (x, y) in self.mission_candidates() {
            if mission.anchors.iter().any(|&(ax, ay)|
                (ax - x).abs() < 10 && (ay - y).abs() < 8) {
                continue;
            }
            let before = self.blueprints.len();
            if let Ok(gid) = self.place_prefab(prefab, x, y, 0) {
                let new_ids: Vec<u32> = self.blueprints[before..]
                    .iter().map(|b| b.id).collect();
                if !new_ids.is_empty() {
                    mission.blueprint_ids.extend(new_ids);
                    mission.group_ids.push(gid);
                    mission.anchors.push((x, y));
                    return Ok(());
                }
            }
        }
        Err(format!("找不到可放置 {prefab} 的空地"))
    }
    fn place_mission_structure(&mut self, structure: &str,
        mission: &mut Mission) -> Result<(), String> {
        for (x, y) in self.mission_candidates() {
            if self.object_at(x, y).is_some() { continue; }
            if let Ok(id) = self.place_blueprint(structure, x, y) {
                if !mission.blueprint_ids.contains(&id) {
                    mission.blueprint_ids.push(id);
                    mission.anchors.push((x, y));
                    return Ok(());
                }
            }
        }
        Err(format!("找不到可放置 {structure} 的空地"))
    }
    pub fn create_mission(&mut self, text: &str)
        -> Result<serde_json::Value, String> {
        let (kind, target, title) = self.parse_mission(text)?;
        let id = self.next_mission_id;
        let mut mission = Mission {
            id, title: title.clone(), kind: kind.clone(),
            target_count: target, status: "active".into(),
            created_tick: self.tick, completed_tick: None,
            blueprint_ids: vec![], group_ids: vec![],
            anchors: vec![], steps: vec![], contributions:
                BTreeMap::new(),
            reward_trust: match kind.as_str() {
                "house" => 6.0 + target as f32,
                "workshop" => 6.0 + target as f32 * 2.0,
                _ => 4.0 + target as f32,
            },
        };
        // Work decomposition: goal -> prefabs/structures ->
        // blueprints (clearing, material delivery, construction
        // and hauling then run through the normal systems).
        let result = (|| -> Result<(), String> {
            match kind.as_str() {
                "house" => {
                    let cabins = ((target + 1) / 2).max(1);
                    mission.steps.push(format!(
                        "分解：{cabins} 間雙人小木屋（床位 ≥ {target}）"));
                    for _ in 0..cabins {
                        self.place_mission_prefab("cabin2",
                            &mut mission)?;
                    }
                }
                "workshop" => {
                    mission.steps.push(format!(
                        "分解：{target} 間工作間預製（工作站＋儲物＋燈＋水缸）"));
                    for _ in 0..target {
                        self.place_mission_prefab("workshop",
                            &mut mission)?;
                    }
                }
                "beds" => {
                    let have = self.objects.iter()
                        .filter(|o| **o == Some(ObjKind::Bed)).count()
                        as i64;
                    let need = (target - have).max(0);
                    mission.steps.push(format!(
                        "分解：現有床 {have}，再建 {need} 張"));
                    for _ in 0..need {
                        self.place_mission_structure("bed",
                            &mut mission)?;
                    }
                }
                "water_tank" => {
                    let have = self.tank_cells().len() as i64;
                    let need = (target - have).max(0);
                    mission.steps.push(format!(
                        "分解：現有水缸 {have}，再建 {need} 個"));
                    for _ in 0..need {
                        self.place_mission_structure("water_tank",
                            &mut mission)?;
                    }
                }
                _ => return Err(format!("unknown mission {kind}")),
            }
            mission.steps.push(
                "清地採集 → 材料交付 → 小人施工 → 完成判定".into());
            mission.steps.push(
                "獎勵：指揮官信任/好感/心情/地位/影響力（不給實體物資）".into());
            Ok(())
        })();
        if let Err(e) = result {
            // roll back blueprints placed for this failed mission
            for bid in &mission.blueprint_ids {
                if let Some(b) = self.blueprints.get_mut(*bid as usize) {
                    b.done = true; b.cancelled = true;
                }
            }
            return Err(e);
        }
        self.next_mission_id += 1;
        self.missions.push(mission);
        self.emit("mission_created", None,
            &[("mission", title.clone()),
              ("kind", kind.clone())]);
        Ok(self.mission_snapshot(id).unwrap_or_default())
    }
    pub fn cancel_mission(&mut self, id: u32)
        -> Result<serde_json::Value, String> {
        let m = self.missions.iter_mut().find(|m| m.id == id)
            .ok_or_else(|| format!("no mission {id}"))?;
        if m.status != "active" {
            return Err(format!("mission {id} already {}", m.status));
        }
        m.status = "cancelled".into();
        let bids = m.blueprint_ids.clone();
        for bid in bids {
            if let Some(b) = self.blueprints.get_mut(bid as usize) {
                if !b.done { b.done = true; b.cancelled = true; }
            }
        }
        Ok(serde_json::json!({"cancelled": id}))
    }
    pub fn apply_mission_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        match v["op"].as_str().unwrap_or("create") {
            "create" => self.create_mission(
                v["text"].as_str().unwrap_or("")),
            "cancel" => self.cancel_mission(
                v["id"].as_u64().unwrap_or(0) as u32),
            "list" => Ok(serde_json::json!({
                "missions": self.missions_snapshot(),
                "leader_id": self.leader_id})),
            op => Err(format!("unknown mission op {op}")),
        }
    }
    fn mission_goal_current(&self, m: &Mission) -> i64 {
        match m.kind.as_str() {
            "house" => {
                let mut beds = 0;
                for y in 0..self.h { for x in 0..self.w {
                    if self.object_at(x, y) == Some(ObjKind::Bed)
                        && self.is_indoor(x, y) { beds += 1; }
                }}
                beds
            }
            "workshop" => self.room_infos.iter()
                .filter(|r| r.purpose == "workshop").count() as i64,
            "beds" => self.objects.iter()
                .filter(|o| **o == Some(ObjKind::Bed)).count() as i64,
            "water_tank" => self.tank_cells().len() as i64,
            _ => 0,
        }
    }
    fn mission_progress(&self, m: &Mission) -> (i64, i64, i64) {
        let total = m.blueprint_ids.len() as i64;
        let done = m.blueprint_ids.iter().filter(|id|
            self.blueprints.get(**id as usize)
                .map_or(false, |b| b.done && !b.cancelled))
            .count() as i64;
        (done, total, self.mission_goal_current(m))
    }
    pub fn mission_snapshot(&self, id: u32)
        -> Option<serde_json::Value> {
        self.missions.iter().find(|m| m.id == id).map(|m| {
            let (done, total, goal) = self.mission_progress(m);
            serde_json::json!({
                "id": m.id, "title": m.title, "kind": m.kind,
                "target_count": m.target_count,
                "status": m.status,
                "created_tick": m.created_tick,
                "completed_tick": m.completed_tick,
                "blueprint_done": done, "blueprint_total": total,
                "goal_current": goal,
                "progress_pct": if total > 0 {
                    done * 100 / total } else { 100 },
                "anchors": m.anchors.iter().map(|&(x, y)|
                    serde_json::json!({"x": x, "y": y}))
                    .collect::<Vec<_>>(),
                "steps": m.steps,
                "contributions": m.contributions,
                "reward": {"trust": m.reward_trust,
                    "kind": "social_only",
                    "note": "信任/好感/心情/地位/影響力，不給實體物資"},
            })
        })
    }
    pub fn missions_snapshot(&self) -> Vec<serde_json::Value> {
        self.missions.iter().rev()
            .filter_map(|m| self.mission_snapshot(m.id)).collect()
    }
    pub fn record_mission_contribution(&mut self,
        blueprint_id: u32, pawn_id: u32) {
        for m in &mut self.missions {
            if m.status == "active"
                && m.blueprint_ids.contains(&blueprint_id) {
                *m.contributions.entry(pawn_id.to_string())
                    .or_insert(0) += 1;
            }
        }
    }
    fn complete_mission(&mut self, idx: usize) {
        let mission = self.missions[idx].clone();
        self.missions[idx].status = "completed".into();
        self.missions[idx].completed_tick = Some(self.tick);
        let total_contrib: i64 = mission.contributions.values()
            .sum();
        let alive: Vec<usize> = self.pawns.iter().enumerate()
            .filter(|(_, p)| p.alive).map(|(i, _)| i).collect();
        let mut top: Option<(u32, i64)> = None;
        for (pid, n) in &mission.contributions {
            if let Ok(pid) = pid.parse::<u32>() {
                if top.map_or(true, |(_, tn)| *n > tn) {
                    top = Some((pid, *n));
                }
            }
        }
        for &i in &alive {
            let pid = self.pawns[i].id;
            let share = if total_contrib > 0 {
                *mission.contributions.get(&pid.to_string())
                    .unwrap_or(&0) as f32 / total_contrib as f32
            } else { 1.0 / alive.len().max(1) as f32 };
            // Social-only reward: trust/affection/mood/status/
            // influence. Contributors gain more status; everyone
            // shares commander trust in the colony's success.
            self.pawns[i].player_trust = (self.pawns[i].player_trust
                + mission.reward_trust * (0.5 + share))
                .clamp(-100.0, 100.0);
            self.pawns[i].player_affection =
                (self.pawns[i].player_affection
                    + mission.reward_trust * 0.4)
                    .clamp(-100.0, 100.0);
            self.pawns[i].social_status = (self.pawns[i]
                .social_status + 2.0 + share * 14.0)
                .clamp(0.0, 100.0);
            self.pawns[i].social_influence = (self.pawns[i]
                .social_influence + 1.5 + share * 12.0
                + self.pawns[i].player_trust.max(0.0) * 0.03)
                .clamp(0.0, 100.0);
            self.pawns[i].mission_thought = Some((
                "mood.mission_completed".into(), 8.0,
                self.tick + self.params.daynight.ticks_per_day));
        }
        // Shadow side: unequal recognition breeds jealousy,
        // factions and defiance -- the social cost of favour.
        if let Some((top_id, _)) = top {
            let top_status = self.pawns.iter()
                .find(|p| p.id == top_id)
                .map(|p| p.social_status).unwrap_or(0.0);
            for &i in &alive {
                let pid = self.pawns[i].id;
                if pid == top_id { continue; }
                let gap = (top_status
                    - self.pawns[i].social_status).max(0.0);
                let envy = (gap * 0.35
                    + if self.pawns[i].player_trust < 0.0 {
                        4.0 } else { 0.0 }).min(18.0);
                self.pawns[i].jealousy = (self.pawns[i].jealousy
                    + envy).clamp(0.0, 100.0);
                let rel = self.rel_mut(pid, top_id);
                rel.affection = (rel.affection - envy * 0.25)
                    .clamp(-100.0, 100.0);
                rel.respect = (rel.respect + envy * 0.1)
                    .clamp(-100.0, 100.0);
            }
        }
        self.update_social_capital(true);
        self.emit("mission_completed", top.map(|(id, _)| id),
            &[("mission", mission.title.clone()),
              ("reward", "social_only".into())]);
    }
    /// Foreman election votes: each settler votes for the peer
    /// they respect/trust most, weighted by status/influence and
    /// commander trust. Returns (pawn_id, votes, score) sorted.
    pub fn leader_votes(&self) -> Vec<(u32, u32, f32)> {
        let alive: Vec<u32> = self.pawns.iter()
            .filter(|p| p.alive).map(|p| p.id).collect();
        let score = |sim: &Self, pid: u32| -> f32 {
            let p = sim.pawns.iter().find(|p| p.id == pid)
                .unwrap();
            let peer: f32 = alive.iter().filter(|&&q| q != pid)
                .map(|&q| { let r = sim.rel(q, pid);
                    r.respect * 0.6 + r.trust * 0.4 })
                .sum::<f32>() / (alive.len() - 1).max(1) as f32;
            p.social_influence + p.social_status + peer * 0.5
                + p.player_trust.max(0.0) * 0.25
        };
        let mut tally: BTreeMap<u32, u32> = alive.iter()
            .map(|id| (*id, 0)).collect();
        for &voter in &alive {
            let choice = alive.iter().filter(|&&c| c != voter)
                .max_by(|&&a, &&b| {
                    let va = { let r = self.rel(voter, a);
                        r.respect + r.trust + score(self, a) * 0.2 };
                    let vb = { let r = self.rel(voter, b);
                        r.respect + r.trust + score(self, b) * 0.2 };
                    va.partial_cmp(&vb)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            if let Some(c) = choice {
                *tally.entry(*c).or_insert(0) += 1;
            }
        }
        let mut out: Vec<(u32, u32, f32)> = alive.iter()
            .map(|id| (*id, tally[id], score(self, *id)))
            .collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(
            b.2.partial_cmp(&a.2)
                .unwrap_or(std::cmp::Ordering::Equal)));
        out
    }
    // ----- story events: refugee / caravan ambush / old gear --
    /// Deterministic story scheduler: every story_interval a
    /// rotating event fires (refugee -> equipment failure ->
    /// caravan ambush when a caravan is present, else refugee).
    /// Same seed+tick => same event (replay/save safe).
    fn tick_story_events(&mut self) {
        // refugee deadline: unanswered refugees leave
        let expired: Vec<u32> = self.incidents.iter()
            .filter(|i| i.kind == "refugee"
                && i.status == "pending"
                && i.expires_tick.map_or(false,
                    |t| self.tick >= t))
            .map(|i| i.id).collect();
        for id in expired {
            if let Some(inc) = self.incidents.iter_mut()
                .find(|i| i.id == id) {
                inc.status = "resolved".into();
                inc.resolved_tick = Some(self.tick);
                inc.detail = "left".into();
            }
            self.emit("refugee_left", None,
                &[("incident", id.to_string())]);
        }
        if self.tick < self.next_event_tick { return; }
        self.next_event_tick = self.tick + self.params.events
            .story_interval_ticks.max(1);
        let seq = self.event_seq;
        self.event_seq += 1;
        match seq % 3 {
            0 => { self.spawn_refugee(); }
            1 => { if !self.fail_old_equipment() {
                       self.spawn_refugee(); } }
            _ => { if self.caravan.is_some() {
                       self.caravan_ambush();
                   } else if !self.fail_old_equipment() {
                       self.spawn_refugee();
                   } }
        }
    }
    pub fn spawn_refugee(&mut self) -> u32 {
        let names = ["阿澈", "小滿", "諾亞", "白露", "阿朔", "青禾"];
        let name = names[(self.event_seq as usize)
            % names.len()].to_string();
        let id = self.next_incident_id;
        self.next_incident_id += 1;
        // Deterministic preview from world_seed + incident id:
        // the player sees name/background/all 12 skills/traits/
        // personality before deciding, and accept builds the
        // pawn from exactly this data (never re-rolled).
        let preview = {
            let mut rng = Rng::new(self.world_seed
                ^ 0x9EF0_0000
                ^ (id as u64).wrapping_mul(0x9E37_79B9));
            let attr = generate_attributes(&mut rng,
                Species::Human);
            RefugeePreview {
                name: name.clone(),
                background: attr.background.clone(),
                species: "Human".into(),
                age: attr.age,
                skills: attr.skills.clone(),
                traits: attr.traits.clone(),
                personality: attr.personality.summary(),
                personality_scores: attr.personality,
            }
        };
        self.incidents.push(Incident { id,
            kind: "refugee".into(), x: 56, y: 56,
            started_tick: self.tick, status: "pending".into(),
            resolved_tick: None, name: name.clone(),
            expires_tick: Some(self.tick + self.params.events
                .refugee_deadline_ticks),
            detail: "seeking_shelter".into(),
            preview: Some(preview) });
        self.emit("incident_refugee", None,
            &[("x", "56".into()), ("y", "56".into()),
              ("name", name), ("incident", id.to_string())]);
        id
    }
    pub fn fail_old_equipment(&mut self) -> bool {
        // oldest station / powered device breaks (舊設備故障)
        let mut cells: Vec<(u64, i32, i32)> = vec![];
        for y in 0..self.h { for x in 0..self.w {
            let Some(kind) = self.object_at(x, y) else {
                continue };
            if !(is_station_kind(kind)
                || Self::is_power_equipment(kind)) { continue; }
            if self.object_state_at(x, y).map_or(false,
                |st| st.broken || st.burning) { continue; }
            let uses = self.object_state_at(x, y)
                .map(|st| st.uses).unwrap_or(0);
            cells.push((uses, x, y));
        }}
        cells.sort_by(|a, b| b.0.cmp(&a.0));
        let Some(&(_, x, y)) = cells.first() else {
            return false };
        if let Some(st) = self.object_state
            .get_mut(&format!("{x},{y}")) {
            st.broken = true;
        }
        let structure = self.object_at(x, y)
            .map(kind_structure).unwrap_or("").to_string();
        let id = self.next_incident_id;
        self.next_incident_id += 1;
        self.incidents.push(Incident { id,
            kind: "equipment_failure".into(), x, y,
            started_tick: self.tick, status: "active".into(),
            resolved_tick: None, name: structure.clone(),
            expires_tick: None, detail: "old_equipment".into(),
            preview: None });
        self.emit("incident_equipment_failure", None,
            &[("x", x.to_string()), ("y", y.to_string()),
              ("structure", structure)]);
        true
    }
    pub fn caravan_ambush(&mut self) -> bool {
        let Some(c) = self.caravan.clone() else {
            return false };
        // deterministic loss: half the caravan stock is taken,
        // prices spike, caravan leaves early; a nearby settler
        // may be hurt defending it
        let mut lost = 0i64;
        if let Some(car) = &mut self.caravan {
            for v in car.stock.values_mut() {
                let take = *v / 2;
                *v -= take; lost += take;
            }
            for price in car.prices.values_mut() {
                *price *= 1.5;
            }
            car.leaves_tick = car.leaves_tick.min(
                self.tick + 600);
        }
        let id = self.next_incident_id;
        self.next_incident_id += 1;
        self.incidents.push(Incident { id,
            kind: "caravan_ambush".into(), x: c.x, y: c.y,
            started_tick: self.tick, status: "active".into(),
            resolved_tick: None, name: c.name.clone(),
            expires_tick: Some(self.tick + 600),
            detail: format!("lost:{lost}"), preview: None });
        self.emit("incident_caravan_ambush", None,
            &[("x", c.x.to_string()), ("y", c.y.to_string()),
              ("caravan", c.name), ("lost", lost.to_string())]);
        true
    }
    pub fn apply_incident_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let op = v["op"].as_str()
            .or_else(|| v["type"].as_str()).unwrap_or("");
        let id = v["id"].as_u64()
            .or_else(|| v["incident_id"].as_u64())
            .ok_or("incident id required")? as u32;
        let idx = self.incidents.iter().position(|i| i.id == id)
            .ok_or_else(|| format!("no incident {id}"))?;
        match op {
            "accept_refugee" | "accept" => {
                if self.incidents[idx].kind != "refugee"
                    || self.incidents[idx].status != "pending" {
                    return Err("refugee not pending".into());
                }
                let name = self.incidents[idx].name.clone();
                let pid = self.pawns.iter().map(|p| p.id)
                    .max().unwrap_or(0) + 1;
                // keep id == index invariant used by dispatch:
                // ids are append-only, never reused
                let pid = pid.max(self.pawns.len() as u32);
                // Same skills/traits/personality the preview
                // showed; old-save incidents without a preview
                // fall back to the previous generation.
                let attr = match &self.incidents[idx].preview {
                    Some(pv) => Attributes {
                        species: Species::Human,
                        age: pv.age,
                        background: pv.background.clone(),
                        skills: pv.skills.clone(),
                        personality: pv.personality_scores,
                        traits: pv.traits.clone(),
                        belonging: 70.0, entertainment: 60.0,
                        hygiene: 80.0, safety: 70.0,
                        move_speed: 1.0, carry_kg: 35.0,
                    },
                    None => {
                        let mut rng = Rng::new(0x9EF0
                            ^ pid as u64 ^ self.tick);
                        generate_attributes(&mut rng,
                            Species::Human)
                    }
                };
                self.pawns.push(Pawn {
                    id: pid, name: name.clone(), x: 56, y: 56,
                    hunger: 55.0, sleep: 70.0, belonging: 45.0,
                    entertainment: 50.0, hygiene: 60.0,
                    safety: 55.0, mood: 55.0, job: None,
                    alive: true, attr: Some(attr),
                    direction: None,
                    knowledge: Default::default(),
                    known_stock: Default::default(),
                    work_priorities: default_work_priorities(),
                    job_queue: vec![], schedule: default_schedule(),
                    bed: None, outfit_policy: default_policy(),
                    diet_policy: default_policy(),
                    allowed_area: None, last_speech: None,
                    last_topic: String::new(), last_chat_tick: 0,
                    player_affection: 5.0, player_trust: 5.0,
                    social_focus: None, focus_since: 0,
                    last_focus_switch: 0, mood_sources: vec![],
                    sleep_thought: None, social_status: 0.0,
                    social_influence: 0.0, jealousy: 0.0,
                    defiance: 0.0, faction: None,
                    mission_thought: None, drafted: false,
                    medical_policy: default_medical_policy(),
                    move_acc: 0.0, conditions: vec![],
                    clothing: None, prosthetics: vec![],
                    away: false, expedition_id: None,
                    leader_assignment: None, weapon: None, attack_target: None, next_attack_tick: 0 });
                self.incidents[idx].status = "resolved".into();
                self.incidents[idx].resolved_tick =
                    Some(self.tick);
                self.incidents[idx].detail = "accepted".into();
                self.emit("refugee_accepted", Some(pid),
                    &[("name", name), ("x", "56".into()),
                      ("y", "56".into())]);
                Ok(serde_json::json!({"id": id,
                    "pawn_id": pid, "status": "accepted"}))
            }
            "refuse_refugee" | "refuse" => {
                if self.incidents[idx].kind != "refugee"
                    || self.incidents[idx].status != "pending" {
                    return Err("refugee not pending".into());
                }
                self.incidents[idx].status = "resolved".into();
                self.incidents[idx].resolved_tick =
                    Some(self.tick);
                self.incidents[idx].detail = "refused".into();
                for p in &mut self.pawns {
                    if p.alive {
                        p.mood = (p.mood - 2.0).max(0.0);
                    }
                }
                self.emit("refugee_refused", None,
                    &[("incident", id.to_string())]);
                Ok(serde_json::json!({"id": id,
                    "status": "refused"}))
            }
            op => Err(format!("unknown incident op {op}")),
        }
    }
    // ----- multi-map expedition skeleton -----
    pub fn apply_expedition_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let op = v["op"].as_str()
            .or_else(|| v["type"].as_str()).unwrap_or("launch");
        match op {
            "launch" => {
                let members: Vec<u32> = v["member_ids"].as_array()
                    .or_else(|| v["members"].as_array())
                    .or_else(|| v["pawn_ids"].as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_u64())
                        .map(|x| x as u32).collect())
                    .unwrap_or_default();
                if members.is_empty() {
                    return Err("member_ids required".into());
                }
                if members.len() > self.params.expedition
                    .max_members.max(1) {
                    return Err("too many expedition members"
                        .into());
                }
                for pid in &members {
                    let p = self.pawns.iter()
                        .find(|q| q.id == *pid && q.alive)
                        .ok_or_else(|| format!(
                            "pawn {pid} not available"))?;
                    if p.away || p.drafted {
                        return Err(format!(
                            "pawn {pid} not available"));
                    }
                }
                let food = v["food"].as_i64().unwrap_or(
                    self.params.expedition.food_per_member
                        * members.len() as i64).max(0);
                let water = v["clean_water"].as_i64().unwrap_or(
                    self.params.expedition.water_per_member
                        * members.len() as i64).max(0);
                if self.stock_of("food") + self.stock_of("meal")
                    < food {
                    return Err("insufficient food supplies"
                        .into());
                }
                if self.stock_of("clean_water") < water {
                    return Err("insufficient clean_water supplies"
                        .into());
                }
                // deduct food first, then meals for the rest
                let mut need = food;
                let take = need.min(self.stock_of("food"));
                self.deduct("food", take); need -= take;
                if need > 0 { self.deduct("meal", need); }
                self.deduct("clean_water", water);
                let seed = v["seed"].as_u64().unwrap_or(
                    0xE9E0 ^ self.tick ^ (members.len() as u64));
                let biomes = ["forest", "riverlands", "ruins",
                              "highlands", "wetlands"];
                let biome = biomes[(seed as usize)
                    % biomes.len()].to_string();
                let destination = v["destination"].as_str()
                    .filter(|t| !t.is_empty())
                    .unwrap_or("未知遺跡").to_string();
                let known = match biome.as_str() {
                    "forest" => vec!["wood", "food", "herb"],
                    "riverlands" => vec!["raw_water", "food",
                                         "clay"],
                    "ruins" => vec!["parts", "scrap_metal",
                                    "steel"],
                    "highlands" => vec!["stone", "iron_ore",
                                        "gold_ore"],
                    _ => vec!["herb", "raw_water", "food"],
                }.iter().map(|t| t.to_string()).collect::<Vec<_>>();
                let map_id = self.next_map_id;
                self.next_map_id += 1;
                self.maps.push(MapSite { id: map_id,
                    name: destination.clone(), seed,
                    biome: biome.clone(),
                    known_resources: known,
                    status: "unexplored".into() });
                let id = self.next_expedition_id;
                self.next_expedition_id += 1;
                let eta = self.tick + self.params.expedition
                    .travel_ticks + self.params.expedition
                    .explore_ticks;
                let mut supplies = BTreeMap::new();
                supplies.insert("food".into(), food);
                supplies.insert("clean_water".into(), water);
                self.expeditions.push(Expedition { id,
                    name: format!("expedition-{id}"),
                    map_id, destination: destination.clone(),
                    seed, biome, member_ids: members.clone(),
                    supplies, depart_tick: self.tick,
                    eta_tick: eta, status: "travelling".into(),
                    findings: vec![], recall_tick: None,
                    recall_progress: 0.0 });
                for pid in &members {
                    if self.pawns.iter().any(|q| q.id == *pid) {
                        self.release_job_holds(
                            self.pawns.iter().position(
                                |q| q.id == *pid).unwrap());
                        let p = self.pawns.iter_mut()
                            .find(|q| q.id == *pid).unwrap();
                        p.job = None; p.away = true;
                        p.expedition_id = Some(id);
                    }
                }
                self.emit("expedition_launched", None,
                    &[("expedition", id.to_string()),
                      ("destination", destination)]);
                Ok(serde_json::json!({"id": id,
                    "map_id": map_id, "eta_tick": eta,
                    "status": "travelling"}))
            }
            "recall" => {
                let id = v["id"].as_u64()
                    .or_else(|| v["expedition_id"].as_u64())
                    .ok_or("expedition id required")? as u32;
                let anchor = self.expeditions.iter()
                    .find(|e| e.id == id
                        && matches!(e.status.as_str(),
                            "travelling" | "exploring"))
                    .map(|e| self.expedition_party_progress(e))
                    .ok_or_else(|| format!(
                        "expedition {id} not active"))?;
                let e = self.expeditions.iter_mut()
                    .find(|e| e.id == id).unwrap();
                e.status = "returning".into();
                e.recall_tick = Some(self.tick);
                e.recall_progress = anchor;
                e.eta_tick = self.tick + self.params.expedition
                    .travel_ticks / 2;
                let eta = e.eta_tick;
                self.emit("expedition_recalled", None,
                    &[("expedition", id.to_string())]);
                Ok(serde_json::json!({"id": id,
                    "eta_tick": eta, "status": "returning"}))
            }
            op => Err(format!("unknown expedition op {op}")),
        }
    }
    fn tick_expeditions(&mut self) {
        let done: Vec<u32> = self.expeditions.iter()
            .filter(|e| matches!(e.status.as_str(),
                        "travelling" | "exploring" | "returning")
                    && self.tick >= e.eta_tick)
            .map(|e| e.id).collect();
        for id in done {
            let Some(e) = self.expeditions.iter()
                .find(|e| e.id == id).cloned() else { continue };
            // findings from destination biome, deterministic
            let loot: Vec<(&str, i64)> = match e.biome.as_str() {
                "forest" => vec![("wood", 6), ("herb", 3)],
                "riverlands" => vec![("food", 6),
                                     ("clean_water", 4)],
                "ruins" => vec![("parts", 4),
                                ("scrap_metal", 4)],
                "highlands" => vec![("stone", 6),
                                    ("iron_ore", 3)],
                _ => vec![("herb", 4), ("food", 4)],
            };
            let recalled = e.status == "returning";
            let (sx, sy) = self.nearest_stockpile((50, 50))
                .unwrap_or((50, 50));
            let mut findings = vec![];
            for (item, n) in loot {
                let n = if recalled { (n / 2).max(1) } else { n };
                self.spawn_item(item, n, sx, sy);
                findings.push(format!("{item}x{n}"));
            }
            findings.push(format!("rumor:{}", e.biome));
            for pid in &e.member_ids {
                if let Some(p) = self.pawns.iter_mut()
                    .find(|q| q.id == *pid) {
                    p.away = false; p.expedition_id = None;
                    p.x = 54; p.y = 54;
                    p.hunger = (p.hunger - 10.0).max(20.0);
                    p.knowledge.insert(
                        format!("expedition.{}", e.biome));
                }
            }
            if let Some(m) = self.maps.iter_mut()
                .find(|m| m.id == e.map_id) {
                m.status = "explored".into();
            }
            if let Some(ex) = self.expeditions.iter_mut()
                .find(|x| x.id == id) {
                ex.status = "completed".into();
                ex.findings = findings;
            }
            self.emit("expedition_returned", None,
                &[("expedition", id.to_string()),
                  ("destination", e.destination.clone()),
                  ("x", sx.to_string()), ("y", sy.to_string())]);
        }
    }
    pub fn expeditions_snapshot(&self) -> serde_json::Value {
        serde_json::json!(self.expeditions.iter().map(|e| {
            let total = (e.eta_tick.saturating_sub(e.depart_tick))
                .max(1) as f32;
            let progress = ((self.tick.saturating_sub(
                e.depart_tick)) as f32 / total).clamp(0.0, 1.0);
            serde_json::json!({
                "id": e.id, "name": e.name, "map_id": e.map_id,
                "destination": e.destination, "seed": e.seed,
                "biome": e.biome, "member_ids": e.member_ids,
                "supplies": e.supplies,
                "depart_tick": e.depart_tick,
                "eta_tick": e.eta_tick, "status": e.status,
                "progress": if e.status == "completed" { 1.0 }
                    else { progress },
                "map_preview": self.expedition_map_preview(e),
                "findings": e.findings })
        }).collect::<Vec<_>>())
    }
    fn leader_focus_for(&self) -> Option<(&'static str, &'static str)> {
        let pop = self.pawns.iter().filter(|q| q.alive && !q.away)
            .count() as i64;
        if self.stock_of("clean_water") < pop {
            return Some(("core:fetch_water", "water_shortage"));
        }
        let food = self.stock_of("food")
            + self.stock_of("meal") + self.stock_of("preserved_food");
        if food < pop * 2 {
            return Some(("core:gather", "food_shortage"));
        }
        if self.blueprint_demand("plank") > self.stock_of("plank")
            || self.stock_of("wood")
                < self.params.production.wood_target {
            return Some(("core:chop", "wood_shortage"));
        }
        if self.current_tech.is_some() {
            return Some(("core:research", "research"));
        }
        None
    }
    /// Foreman actively assigns work (組長主動分工): every
    /// interval the leader picks the colony's top shortage and
    /// assigns idle settlers by skill/priority. Acceptance is
    /// deterministic from trust in the leader + commander trust
    /// - jealousy/defiance; refusal is recorded and feeds
    /// defiance, acceptance feeds trust. Assignments expire and
    /// completion is tracked in complete_job.
    fn tick_leader_assignments(&mut self) {
        // expire stale assignments
        for p in &mut self.pawns {
            if let Some(a) = &mut p.leader_assignment {
                if a.status == "accepted"
                    && self.tick >= a.expires_tick {
                    a.status = "expired".into();
                }
            }
        }
        let interval = self.params.social
            .leader_assignment_interval_ticks.max(1);
        let elapsed = if self.last_leader_assignment_tick
                <= self.tick {
            self.tick - self.last_leader_assignment_tick
        } else { interval };
        if self.tick == 0 || elapsed < interval {
            return;
        }
        let Some(leader_id) = self.leader_id else { return };
        if !self.pawns.iter().any(|p| p.id == leader_id
            && p.alive && !p.away) { return; }
        let Some((action, reason)) = self.leader_focus_for()
            else { return };
        self.last_leader_assignment_tick = self.tick;
        let group = action_work_group(action);
        let skill = match action {
            "core:chop" | "core:gather" | "core:fetch_water" =>
                "gathering",
            "core:research" => "research",
            _ => "",
        };
        let mut candidates: Vec<u32> = self.pawns.iter()
            .filter(|p| p.alive && !p.away && !p.drafted
                && p.id != leader_id
                && p.leader_assignment.as_ref().map_or(true,
                    |a| a.status != "accepted"
                        || self.tick >= a.expires_tick)
                && group.map_or(true,
                    |g| p.work_priority(g) > 0)
                && p.hunger >= self.params.thresholds.hunger_eat
                && p.sleep >= self.sleep_threshold_for(p))
            .map(|p| p.id).collect();
        candidates.sort_by_key(|id| {
            let p = self.pawns.iter().find(|q| q.id == *id)
                .unwrap();
            (group.map_or(3, |g| p.work_priority(g)),
             std::cmp::Reverse(p.skill_level(skill)), *id) });
        for pid in candidates.into_iter().take(3) {
            let rel = self.rel(pid, leader_id);
            let p = self.pawns.iter().find(|q| q.id == pid)
                .unwrap();
            let obedience = 0.55 + rel.trust as f32 / 200.0
                + p.player_trust / 200.0
                - p.defiance / 200.0 - p.jealousy / 300.0;
            let roll = Self::det_frac(0x1EAD,
                pid as u64, self.tick / interval);
            let accepted = roll < obedience.clamp(0.05, 0.98);
            let assignment = LeaderAssignment {
                leader_id, action_id: action.into(),
                reason: reason.into(),
                assigned_tick: self.tick,
                expires_tick: self.tick + self.params.social
                    .leader_assignment_duration_ticks,
                status: if accepted { "accepted" }
                    else { "refused" }.into() };
            self.leader_assignment_history
                .push(assignment.clone());
            if self.leader_assignment_history.len() > 60 {
                self.leader_assignment_history.remove(0);
            }
            if let Some(p) = self.pawns.iter_mut()
                .find(|q| q.id == pid) {
                p.leader_assignment = Some(assignment);
                if accepted {
                    p.social_influence = (p.social_influence
                        + 0.5).clamp(0.0, 100.0);
                } else {
                    p.defiance = (p.defiance + 3.0)
                        .clamp(0.0, 100.0);
                    p.jealousy = (p.jealousy + 2.0)
                        .clamp(0.0, 100.0);
                }
            }
            self.record_decision(pid, action,
                if accepted { "leader" } else { "leader_refused" });
            self.emit(if accepted { "leader_assigned" }
                      else { "leader_assignment_refused" },
                Some(pid),
                &[("action", action.into()),
                  ("reason", reason.into()),
                  ("leader", leader_id.to_string())]);
        }
    }
    pub fn leader_snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.leader_id,
            "name": self.leader_id.and_then(|id| self.pawns
                .iter().find(|p| p.id == id)
                .map(|p| p.name.clone())),
            "mode": self.leader_mode,
            "appointed_id": self.appointed_leader_id,
            "work_bonus": self.params.social.leader_work_bonus,
            "radius": self.params.social.leader_radius,
            "last_election_tick": self.last_election_tick,
            "assignments": self.pawns.iter()
                .filter(|p| p.alive)
                .filter_map(|p| p.leader_assignment.as_ref()
                    .map(|a| serde_json::json!({
                        "pawn_id": p.id, "name": p.name,
                        "leader_id": a.leader_id,
                        "action_id": a.action_id,
                        "reason": a.reason,
                        "assigned_tick": a.assigned_tick,
                        "expires_tick": a.expires_tick,
                        "status": a.status })))
                .collect::<Vec<_>>(),
            "last_assignment_tick":
                self.last_leader_assignment_tick,
            "votes": self.leader_votes().iter()
                .map(|(pid, votes, score)| serde_json::json!({
                    "pawn_id": pid,
                    "name": self.pawns.iter()
                        .find(|p| p.id == *pid)
                        .map(|p| p.name.clone()),
                    "votes": votes, "score": score }))
                .collect::<Vec<_>>(),
        })
    }
    /// Foreman command: appoint (player override, coexists with
    /// election), elect now, or clear appointment back to votes.
    pub fn apply_leader_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        match v["op"].as_str().unwrap_or("") {
            "appoint" => {
                let pid = v["pawn_id"].as_u64()
                    .ok_or("pawn_id required")? as u32;
                if !self.pawns.iter()
                    .any(|p| p.id == pid && p.alive) {
                    return Err(format!("pawn {pid} not available"));
                }
                let votes = self.leader_votes();
                let top_votes = votes.first().map(|v| v.1)
                    .unwrap_or(0);
                let mine = votes.iter().find(|v| v.0 == pid)
                    .map(|v| v.1).unwrap_or(0);
                self.leader_mode = "appointed".into();
                self.appointed_leader_id = Some(pid);
                self.leader_id = Some(pid);
                // appointing over the settlers' favourite breeds
                // jealousy -- favour has a social cost
                if mine < top_votes {
                    for p in &mut self.pawns {
                        if p.alive && p.id != pid {
                            p.jealousy = (p.jealousy + self.params
                                .social.leader_appoint_jealousy)
                                .clamp(0.0, 100.0);
                        }
                    }
                }
                if let Some(p) = self.pawns.iter_mut()
                    .find(|p| p.id == pid) {
                    p.social_status = (p.social_status + 4.0)
                        .clamp(0.0, 100.0);
                    p.social_influence = (p.social_influence + 4.0)
                        .clamp(0.0, 100.0);
                }
                self.emit("leader_appointed", Some(pid),
                    &[("leader", self.pawns.iter()
                        .find(|p| p.id == pid)
                        .map(|p| p.name.clone())
                        .unwrap_or_default())]);
                self.update_social_capital(false);
                Ok(serde_json::json!({"leader": self
                    .leader_snapshot()}))
            }
            "assign_now" => {
                self.last_leader_assignment_tick = self.tick
                    .wrapping_sub(self.params.social
                        .leader_assignment_interval_ticks.max(1));
                self.tick_leader_assignments();
                Ok(serde_json::json!({"leader":
                    self.leader_snapshot()}))
            }
            "elect" | "clear_appointment" => {
                self.leader_mode = "elected".into();
                self.appointed_leader_id = None;
                self.update_social_capital(true);
                Ok(serde_json::json!({"leader": self
                    .leader_snapshot()}))
            }
            op => Err(format!("unknown leader op {op}")),
        }
    }
    /// Status/influence/faction/leader/defiance from commander
    /// trust + peer respect. Called on mission completion and
    /// daily (election). Factions are emergent labels settlers
    /// fall into; the player does not assign them.
    pub fn update_social_capital(&mut self, elect: bool) {
        let alive: Vec<u32> = self.pawns.iter()
            .filter(|p| p.alive).map(|p| p.id).collect();
        if alive.is_empty() { return; }
        for &pid in &alive {
            let peer: f32 = alive.iter().filter(|&&q| q != pid)
                .map(|&q| { let r = self.rel(q, pid);
                    r.respect * 0.6 + r.trust * 0.4 })
                .sum::<f32>() / (alive.len() - 1).max(1) as f32;
            if let Some(p) = self.pawns.iter_mut()
                .find(|p| p.id == pid) {
                // commander trust is social capital among peers
                p.social_influence = (p.social_influence * 0.92
                    + p.player_trust.max(0.0) * 0.08
                    + peer.max(0.0) * 0.05).clamp(0.0, 100.0);
                p.social_status = (p.social_status * 0.96
                    + p.social_influence * 0.04).clamp(0.0, 100.0);
                p.jealousy = (p.jealousy * 0.94).clamp(0.0, 100.0);
                p.defiance = (p.jealousy * 0.55
                    + (-p.player_trust).max(0.0) * 0.45
                    + (50.0 - p.mood).max(0.0) * 0.25
                    - p.social_status * 0.08).clamp(0.0, 100.0);
            }
        }
        // leader election by settler votes (leader_votes);
        // a player appointment overrides elections until cleared
        if self.leader_mode == "appointed" {
            if let Some(pid) = self.appointed_leader_id {
                if alive.contains(&pid) {
                    self.leader_id = Some(pid);
                } else {
                    self.leader_mode = "elected".into();
                    self.appointed_leader_id = None;
                }
            }
        }
        let best = self.leader_votes().first()
            .map(|(pid, _, score)| (*pid, *score));
        if elect && self.leader_mode != "appointed" {
            if let Some((leader, _)) = best {
                if self.leader_id != Some(leader) {
                    self.leader_id = Some(leader);
                    self.emit("leader_elected", Some(leader),
                        &[("leader", self.pawns.iter()
                            .find(|p| p.id == leader)
                            .map(|p| p.name.clone())
                            .unwrap_or_default())]);
                }
                self.last_election_tick = self.tick;
            }
        }
        // emergent factions around the leader / against favour
        if let Some(leader) = self.leader_id {
            for &pid in &alive {
                let rel = self.rel(pid, leader);
                let (jealousy, trust, influence) = self.pawns
                    .iter().find(|p| p.id == pid)
                    .map(|p| (p.jealousy, p.player_trust,
                              p.social_influence))
                    .unwrap_or((0.0, 0.0, 0.0));
                let faction = if pid == leader
                    || (rel.affection >= 8.0 && trust >= 0.0) {
                    Some("commander_circle".to_string())
                } else if jealousy >= 18.0 || trust <= -15.0 {
                    Some("autonomists".to_string())
                } else if influence >= 12.0 {
                    Some("independents".to_string())
                } else { None };
                if let Some(p) = self.pawns.iter_mut()
                    .find(|p| p.id == pid) {
                    p.faction = faction;
                }
            }
        }
    }
    pub fn update_missions(&mut self) {
        // daily election / social-capital drift
        let tpd = self.params.daynight.ticks_per_day.max(1);
        if self.tick >= self.last_election_tick + tpd
            && self.pawns.iter().any(|p| p.alive) {
            self.update_social_capital(true);
        }
        for idx in 0..self.missions.len() {
            if self.missions[idx].status != "active" { continue; }
            let m = self.missions[idx].clone();
            let (done, total, goal) = self.mission_progress(&m);
            let blueprints_done = total == 0 || done >= total;
            if blueprints_done && goal >= m.target_count {
                self.complete_mission(idx);
            }
        }
    }

    /// Save-slot metadata shown in the save UI (host adds saved_at
    /// wall-clock + slot name; core supplies game state facts).
    pub fn save_meta(&self) -> serde_json::Value {
        serde_json::json!({
            "tick": self.tick,
            "day": self.tick / self.params.daynight.ticks_per_day.max(1) + 1,
            "hour": self.hour_of_day(),
            "season": self.season(),
            "population": self.pawns.iter().filter(|q| q.alive).count(),
            "mode": self.save_settings.mode,
            "autosave": self.save_settings.autosave,
            "save_version": 3,
        })
    }
    /// Host polls this after stepping; true once per due autosave.
    pub fn take_autosave_due(&mut self) -> bool {
        if self.autosave_due {
            self.autosave_due = false;
            self.last_autosave_tick = self.tick;
            true
        } else { false }
    }
    /// Save-system command entry shared by web server + Pages WASM.
    /// Storage itself is host-side; core handles settings, autosave
    /// acknowledgement, export (returns save JSON) and import
    /// (loads save JSON, preserving the host-supplied AI api_key).
    pub fn apply_save_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        match v["op"].as_str().unwrap_or("") {
            "settings" => {
                let mode = v["mode"].as_str().unwrap_or("free");
                let autosave = v["autosave"].as_str().unwrap_or("daily");
                if !matches!(mode, "free" | "ironman") {
                    return Err(format!("unknown save mode {mode}"));
                }
                if !matches!(autosave,
                             "off" | "daily" | "half_daily" | "event") {
                    return Err(format!("unknown autosave {autosave}"));
                }
                self.save_settings.mode = mode.into();
                self.save_settings.autosave = autosave.into();
                Ok(serde_json::json!({"mode": mode,
                                      "autosave": autosave}))
            }
            "ack_autosave" => Ok(serde_json::json!(
                {"due": self.take_autosave_due()})),
            "meta" => Ok(self.save_meta()),
            "export" => Ok(serde_json::json!(
                {"meta": self.save_meta(), "data": self.save_json()})),
            "import" => {
                let data = v["data"].as_str()
                    .ok_or("import needs data string")?;
                // accept wrapper {meta, data:{...}|"..."} or raw save
                let inner: String = match serde_json::from_str::<serde_json::Value>(data) {
                    Ok(w) if w.get("data").is_some() => match &w["data"] {
                        serde_json::Value::String(t) => t.clone(),
                        other => other.to_string(),
                    },
                    _ => data.to_string(),
                };
                let key = self.ai_config.api_key.clone();
                self.load_json(&inner)?;
                if self.ai_config.api_key.is_empty() {
                    self.ai_config.api_key = key;
                }
                Ok(serde_json::json!({"meta": self.save_meta()}))
            }
            op => Err(format!("unknown save op {op}")),
        }
    }
    pub fn save_json(&self) -> String {
        // tutorial pending events: unscanned events ride along
        // (events themselves are not saved)
        let tutorial_save = {
            let mut t = self.tutorial.clone();
            let from = t.seen_events.min(self.events.len());
            t.pending_events = self.events[from..].iter()
                .map(|e| TutorialPendingEvent {
                    kind: e.kind.clone(),
                    params: e.params.clone() }).collect();
            t
        };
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
            "power": {"stored": self.power_stored, "gen": self.power_gen, "use": self.power_use, "cap": self.power_cap, "outage": self.power_outage, "solar": self.power_solar, "wind": self.power_wind, "wood": self.power_wood},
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
            "incidents": self.incidents,
            "next_incident_id": self.next_incident_id,
            "save_settings": self.save_settings,
            "last_autosave_tick": self.last_autosave_tick,
            "missions": self.missions,
            "next_mission_id": self.next_mission_id,
            "leader_id": self.leader_id,
            "leader_mode": self.leader_mode,
            "appointed_leader_id": self.appointed_leader_id,
            "last_election_tick": self.last_election_tick,
            "remote_orders": self.remote_orders,
            "next_remote_order_id": self.next_remote_order_id,
            "weather": self.weather,
            "animals": self.animals,
            "next_animal_id": self.next_animal_id,
            "caravan": self.caravan,
            "next_caravan_tick": self.next_caravan_tick,
            "caravan_seq": self.caravan_seq,
            "faction_demands": self.faction_demands,
            "next_faction_demand_id":
                self.next_faction_demand_id,
            "last_faction_demand_tick":
                self.last_faction_demand_tick,
            "expeditions": self.expeditions,
            "next_expedition_id": self.next_expedition_id,
            "maps": self.maps,
            "next_map_id": self.next_map_id,
            "next_event_tick": self.next_event_tick,
            "event_seq": self.event_seq,
            "last_leader_assignment_tick":
                self.last_leader_assignment_tick,
            "leader_assignment_history":
                self.leader_assignment_history,
            "world_seed": self.world_seed,
            "hostiles": self.hostiles,
            "next_hostile_id": self.next_hostile_id,
            "next_raid_tick": self.next_raid_tick,
            "raid_seq": self.raid_seq,
            "tutorial": tutorial_save,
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
        // Restore saved power exactly when present: recomputing at
        // load time uses the load tick's daylight and made
        // save/load state hashes differ. Next step recomputes from
        // entities anyway. Old saves without power fields fall
        // back to recompute.
        if v["power"].is_object() {
            self.power_gen = v["power"]["gen"].as_f64().unwrap_or(0.0);
            self.power_use = v["power"]["use"].as_f64().unwrap_or(0.0);
            self.power_cap = v["power"]["cap"].as_f64()
                .unwrap_or_else(|| self.power_capacity());
            self.power_outage = v["power"]["outage"].as_bool()
                .unwrap_or(false);
            self.power_solar = v["power"]["solar"].as_f64()
                .unwrap_or(0.0);
            self.power_wind = v["power"]["wind"].as_f64()
                .unwrap_or(0.0);
            self.power_wood = v["power"]["wood"].as_f64()
                .unwrap_or(0.0);
            self.power_stored = self.power_stored
                .clamp(0.0, self.power_cap.max(0.0));
        } else {
            self.recompute_power(false);
        }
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
        if let Ok(cfg) = serde_json::from_value::<SaveSettings>(
            v["save_settings"].clone()) {
            self.save_settings = cfg;
        }
        self.last_autosave_tick =
            v["last_autosave_tick"].as_u64().unwrap_or(0);
        self.incidents = serde_json::from_value(
            v["incidents"].clone()).unwrap_or_default();
        self.next_incident_id = v["next_incident_id"].as_u64()
            .unwrap_or(self.incidents.len() as u64) as u32;
        self.missions = serde_json::from_value(
            v["missions"].clone()).unwrap_or_default();
        self.next_mission_id = v["next_mission_id"].as_u64()
            .unwrap_or(self.missions.len() as u64) as u32;
        self.leader_id = v["leader_id"].as_u64().map(|x| x as u32);
        self.last_election_tick = v["last_election_tick"].as_u64()
            .unwrap_or(0);
        // weather: old saves have none -> clear default, first
        // step re-rolls for the loaded season
        self.weather = serde_json::from_value::<Weather>(
            v["weather"].clone()).unwrap_or_default();
        if !WEATHER_KINDS.contains(&self.weather.kind.as_str()) {
            self.weather.kind = "clear".into();
            self.weather.precipitation = 0.0;
        }
        self.weather.precipitation =
            self.weather.precipitation.clamp(0.0, 1.0);
        // pawn fields from old saves default via serde; sanitise
        // a hand-edited medical policy back to a known value
        for p in &mut self.pawns {
            if !MEDICAL_POLICIES.contains(
                &p.medical_policy.as_str()) {
                p.medical_policy = default_medical_policy();
            }
        }
        self.animals = serde_json::from_value(
            v["animals"].clone()).unwrap_or_default();
        self.next_animal_id = v["next_animal_id"].as_u64()
            .unwrap_or(self.animals.len() as u64) as u32;
        if v.get("animals").is_none() {
            // saves from before core animals (any version):
            // seed wildlife once; a present-but-empty list
            // (all animals dead/released) stays empty
            self.spawn_initial_animals(42);
        }
        self.caravan = serde_json::from_value(
            v["caravan"].clone()).unwrap_or_default();
        self.next_caravan_tick = v["next_caravan_tick"].as_u64()
            .unwrap_or(self.tick
                + self.params.trade.first_arrival_ticks);
        self.caravan_seq = v["caravan_seq"].as_u64()
            .unwrap_or(0) as u32;
        self.faction_demands = serde_json::from_value(
            v["faction_demands"].clone()).unwrap_or_default();
        self.next_faction_demand_id =
            v["next_faction_demand_id"].as_u64()
                .unwrap_or(self.faction_demands.len() as u64) as u32;
        self.last_faction_demand_tick =
            v["last_faction_demand_tick"].as_u64().unwrap_or(0);
        self.leader_mode = v["leader_mode"].as_str()
            .unwrap_or("elected").to_string();
        self.appointed_leader_id = v["appointed_leader_id"]
            .as_u64().map(|n| n as u32);
        if self.leader_mode == "appointed"
            && self.appointed_leader_id.is_none() {
            self.leader_mode = "elected".into();
        }
        self.remote_orders = serde_json::from_value(
            v["remote_orders"].clone()).unwrap_or_default();
        self.next_remote_order_id = v["next_remote_order_id"]
            .as_u64().unwrap_or(self.remote_orders.len() as u64)
            as u32;
        self.expeditions = serde_json::from_value(
            v["expeditions"].clone()).unwrap_or_default();
        self.next_expedition_id = v["next_expedition_id"].as_u64()
            .unwrap_or(self.expeditions.len() as u64) as u32;
        self.maps = serde_json::from_value(v["maps"].clone())
            .unwrap_or_default();
        if self.maps.is_empty() {
            self.maps.push(MapSite { id: 0, name: "home".into(),
                seed: 42, biome: "temperate".into(),
                known_resources: vec!["wood".into()],
                status: "home".into() });
        }
        self.next_map_id = v["next_map_id"].as_u64()
            .unwrap_or(self.maps.len() as u64) as u32;
        self.next_event_tick = v["next_event_tick"].as_u64()
            .unwrap_or(self.tick + self.params.events
                .story_interval_ticks);
        self.event_seq = v["event_seq"].as_u64().unwrap_or(0)
            as u32;
        self.last_leader_assignment_tick =
            v["last_leader_assignment_tick"].as_u64().unwrap_or(0);
        self.leader_assignment_history = serde_json::from_value(
            v["leader_assignment_history"].clone())
            .unwrap_or_default();
        // combat / seed / tutorial: old saves have none of
        // these; world_seed falls back to the home map seed so
        // share_code still describes the loaded world, hostiles
        // start empty, raids reschedule one interval out, and
        // the tutorial starts fresh.
        self.world_seed = v["world_seed"].as_u64()
            .or_else(|| self.maps.iter()
                .find(|m| m.status == "home")
                .map(|m| m.seed))
            .unwrap_or(42);
        self.hostiles = serde_json::from_value(
            v["hostiles"].clone()).unwrap_or_default();
        self.next_hostile_id = v["next_hostile_id"].as_u64()
            .unwrap_or(self.hostiles.len() as u64) as u32;
        self.next_raid_tick = v["next_raid_tick"].as_u64()
            .unwrap_or(self.tick + self.params.combat
                .raid_interval_ticks.max(1));
        self.raid_seq = v["raid_seq"].as_u64().unwrap_or(0)
            as u32;
        self.tutorial = serde_json::from_value(
            v["tutorial"].clone()).unwrap_or_default();
        self.tutorial.seen_events = 0;
        // sanitise pawn weapon / attack target from hand-edited
        // or stale saves
        let hostile_ids: std::collections::BTreeSet<u32> =
            self.hostiles.iter().map(|h| h.id).collect();
        for p in &mut self.pawns {
            if p.weapon.as_deref().map_or(false,
                |w| !WEAPONS.contains(&w)) {
                p.weapon = None;
            }
            if p.attack_target.map_or(false,
                |t| !hostile_ids.contains(&t)) {
                p.attack_target = None;
            }
            for c in &mut p.conditions {
                if !BODY_PARTS.contains(&c.body_part.as_str()) {
                    c.body_part = "torso".into();
                }
            }
        }
        self.rooms_dirty = true;
        self.autosave_due = false;
        self.ai_requests.clear();
        self.dirty_tiles.clear();
        self.events.clear();
        self.decisions.clear();
        self.diff_event_cursor = 0;
        self.diff_decision_cursor = 0;
        Ok(())
    }
}

/// Live tutorial state owned by Sim (mods/tutorial steps, event
/// driven). `done` is per-step; `current` is derived as the first
/// unfinished step. Saved + hashed; old saves start fresh.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TutorialState {
    #[serde(default)] pub done: Vec<bool>,
    #[serde(default)] pub skipped: bool,
    /// Events already scanned for step completion (index into
    /// Sim.events; reset on load because events are not saved).
    #[serde(skip)] pub seen_events: usize,
    /// Unscanned events carried through a save (events
    /// themselves are not saved): populated by save_json from
    /// events[seen_events..], consumed by the next tick after
    /// load so save/load continuation stays exact even when
    /// saving between an event and the next tick.
    #[serde(default)]
    pub pending_events: Vec<TutorialPendingEvent>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TutorialPendingEvent {
    pub kind: String,
    #[serde(default)] pub params: BTreeMap<String, String>,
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

// ---------- combat / seed sharing / tutorial / expedition map ----------
// Combat basics: crafted weapons (club/bow) equipped by command,
// raid incidents spawning hostiles (wolves/raiders) that move to
// and attack settlers, drafted settlers auto-attacking in range,
// explicit player attack orders (chase + attack), body-part
// injury conditions with bleeding and downed state, and loot
// drops. Ranges are Manhattan distance; all numbers are
// params.combat. Deterministic: no RNG stream consumption
// (det_frac / seed-derived streams only), so replay and
// save/load reproduce combat exactly.
impl Sim {
    /// (range, damage, cooldown_ticks, skill) for a weapon id;
    /// None / unknown = unarmed.
    pub fn weapon_stats(&self, weapon: Option<&str>)
        -> (i32, f32, u64, &'static str) {
        let c = &self.params.combat;
        match weapon {
            Some("club") => (c.club_range.max(1), c.club_damage,
                c.club_cooldown_ticks.max(1), "melee"),
            Some("bow") => (c.bow_range.max(1), c.bow_damage,
                c.bow_cooldown_ticks.max(1), "shooting"),
            _ => (c.unarmed_range.max(1), c.unarmed_damage,
                c.unarmed_cooldown_ticks.max(1), "melee"),
        }
    }
    /// (health, damage, range, cooldown_ticks, move_interval)
    pub fn hostile_stats(&self, kind: &str)
        -> (f32, f32, i32, u64, u64) {
        let c = &self.params.combat;
        match kind {
            "raider" => (c.raider_health, c.raider_damage,
                c.raider_range.max(1),
                c.raider_cooldown_ticks.max(1),
                c.raider_move_interval_ticks.max(1)),
            _ => (c.wolf_health, c.wolf_damage,
                c.wolf_range.max(1), c.wolf_cooldown_ticks.max(1),
                c.wolf_move_interval_ticks.max(1)),
        }
    }
    /// Downed (倒地): worst condition at/above the combat
    /// threshold. Downed pawns cannot work, move or fight;
    /// hostiles prefer standing targets so rescue is possible.
    pub fn pawn_downed(&self, p: &Pawn) -> bool {
        p.alive && Self::pawn_max_severity(p)
            >= self.params.combat.downed_severity
    }
    fn pawn_index(&self, pawn_id: u32) -> Result<usize, String> {
        self.pawns.iter().position(|p| p.id == pawn_id && p.alive)
            .ok_or_else(|| format!("pawn {pawn_id} not available"))
    }
    /// Equip a weapon from stock (combat command). The old
    /// weapon, if any, drops as an item at the pawn's feet --
    /// weapons are real items, never conjured or destroyed.
    pub fn equip_weapon(&mut self, pawn_id: u32, weapon: &str)
        -> Result<serde_json::Value, String> {
        if !WEAPONS.contains(&weapon) {
            return Err(format!("unknown weapon {weapon}"));
        }
        let pi = self.pawn_index(pawn_id)?;
        if self.pawns[pi].away {
            return Err(format!("pawn {pawn_id} not available"));
        }
        if self.pawns[pi].weapon.as_deref() == Some(weapon) {
            return Ok(serde_json::json!({"pawn_id": pawn_id,
                "weapon": weapon, "already_equipped": true}));
        }
        if self.stock_of(weapon) <= 0 {
            return Err(format!("insufficient {weapon}"));
        }
        self.deduct(weapon, 1);
        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
        if let Some(old) = self.pawns[pi].weapon.take() {
            self.spawn_item(&old, 1, px, py);
        }
        self.pawns[pi].weapon = Some(weapon.to_string());
        self.emit("weapon_equipped", Some(pawn_id),
            &[("item", weapon.to_string())]);
        Ok(serde_json::json!({"pawn_id": pawn_id,
            "weapon": weapon}))
    }
    pub fn unequip_weapon(&mut self, pawn_id: u32)
        -> Result<serde_json::Value, String> {
        let pi = self.pawn_index(pawn_id)?;
        let Some(old) = self.pawns[pi].weapon.take() else {
            return Err("no weapon equipped".into()) };
        let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
        self.spawn_item(&old, 1, px, py);
        self.emit("weapon_unequipped", Some(pawn_id),
            &[("item", old.clone())]);
        Ok(serde_json::json!({"pawn_id": pawn_id,
            "weapon": serde_json::Value::Null,
            "unequipped": old}))
    }
    /// Explicit player attack order: drafts the pawn (combat is
    /// player-controlled), clears its job, and chases the target
    /// until in weapon range, then attacks on cooldown.
    pub fn order_attack(&mut self, pawn_id: u32, hostile_id: u32)
        -> Result<serde_json::Value, String> {
        let pi = self.pawn_index(pawn_id)?;
        if self.pawns[pi].away || self.pawn_downed(&self.pawns[pi]) {
            return Err(format!("pawn {pawn_id} not available"));
        }
        if !self.hostiles.iter().any(|h| h.id == hostile_id) {
            return Err(format!("no hostile {hostile_id}"));
        }
        if !self.pawns[pi].drafted {
            self.set_drafted(pawn_id, true)?;
        }
        let pi = self.pawn_index(pawn_id)?;
        self.release_job_holds(pi);
        self.pawns[pi].job = None;
        self.pawns[pi].attack_target = Some(hostile_id);
        self.record_decision(pawn_id, "core:attack", "player");
        Ok(serde_json::json!({"pawn_id": pawn_id,
            "hostile_id": hostile_id, "drafted": true}))
    }
    /// Combat command shared by web POST /combat, serve type
    /// "combat" and WASM cmd. Ops: equip {pawn_id, weapon},
    /// unequip {pawn_id}, attack {pawn_id, hostile_id|target_id},
    /// stop_attack {pawn_id}.
    pub fn apply_combat_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let op = v["op"].as_str()
            .or_else(|| v["type"].as_str()).unwrap_or("");
        let pawn_id = v["pawn_id"].as_u64()
            .ok_or("pawn_id required")? as u32;
        match op {
            "equip" => {
                let weapon = v["weapon"].as_str()
                    .or_else(|| v["item"].as_str())
                    .ok_or("weapon required")?;
                self.equip_weapon(pawn_id, weapon)
            }
            "unequip" => self.unequip_weapon(pawn_id),
            "attack" => {
                let hid = v["hostile_id"].as_u64()
                    .or_else(|| v["target_id"].as_u64())
                    .or_else(|| v["id"].as_u64())
                    .ok_or("hostile_id required")? as u32;
                self.order_attack(pawn_id, hid)
            }
            "stop_attack" => {
                let pi = self.pawn_index(pawn_id)?;
                self.pawns[pi].attack_target = None;
                Ok(serde_json::json!({"pawn_id": pawn_id,
                    "attack_target": serde_json::Value::Null}))
            }
            op => Err(format!("unknown combat op {op}")),
        }
    }
    pub fn spawn_hostile(&mut self, kind: &str, x: i32, y: i32,
                         raid_id: Option<u32>) -> u32 {
        let (health, ..) = self.hostile_stats(kind);
        let id = self.next_hostile_id;
        self.next_hostile_id += 1;
        self.hostiles.push(Hostile { id, kind: kind.into(),
            x: x.clamp(0, self.w - 1), y: y.clamp(0, self.h - 1),
            health, max_health: health, raid_id,
            target_pawn_id: None, next_attack_tick: 0,
            last_move_tick: self.tick });
        id
    }
    /// Raid incident: wolves + raiders enter from one map edge
    /// (deterministic from world_seed + raid sequence) and head
    /// for the colony. Returns the incident id; the incident
    /// resolves when its last hostile dies.
    pub fn spawn_raid(&mut self) -> u32 {
        let seq = self.raid_seq;
        self.raid_seq += 1;
        let mut rng = Rng::new(self.world_seed
            ^ 0x9A1D_0000 ^ (seq as u64).wrapping_mul(0x9E37_79B9));
        let side = rng.below(4);
        let along = 20 + rng.below(60) as i32;
        let (mw, mh) = (self.w, self.h);
        let edge = |i: i32| -> (i32, i32) {
            let a = (along + i * 2).clamp(1, 98);
            match side {
                0 => (a, 1),       // north
                1 => (a, mh - 2),  // south
                2 => (1, a),       // west
                _ => (mw - 2, a),  // east
            }
        };
        let wolves = self.params.combat.raid_wolf_count;
        let raiders = self.params.combat.raid_raider_count;
        let (ix, iy) = edge(0);
        let id = self.next_incident_id;
        self.next_incident_id += 1;
        self.incidents.push(Incident { id, kind: "raid".into(),
            x: ix, y: iy, started_tick: self.tick,
            status: "active".into(), resolved_tick: None,
            name: String::new(), expires_tick: None,
            detail: format!("wolves:{wolves},raiders:{raiders}"),
            preview: None });
        let mut i = 0;
        for _ in 0..wolves {
            let (x, y) = edge(i); i += 1;
            let (x, y) = if self.walkable_at(x, y) { (x, y) }
                else { self.nearest_walkable(x, y)
                    .unwrap_or((x, y)) };
            self.spawn_hostile("wolf", x, y, Some(id));
        }
        for _ in 0..raiders {
            let (x, y) = edge(i); i += 1;
            let (x, y) = if self.walkable_at(x, y) { (x, y) }
                else { self.nearest_walkable(x, y)
                    .unwrap_or((x, y)) };
            self.spawn_hostile("raider", x, y, Some(id));
        }
        self.emit("incident_raid", None,
            &[("x", ix.to_string()), ("y", iy.to_string()),
              ("incident", id.to_string()),
              ("wolves", wolves.to_string()),
              ("raiders", raiders.to_string())]);
        id
    }
    /// Damage a hostile; death drops loot, clears attack orders
    /// on it, and resolves its raid incident when it was the
    /// last one. Returns true if it died.
    pub fn damage_hostile(&mut self, hostile_id: u32,
                          damage: f32,
                          attacker: Option<u32>) -> bool {
        let Some(hi) = self.hostiles.iter()
            .position(|h| h.id == hostile_id) else {
            return false };
        self.hostiles[hi].health -= damage.max(0.0);
        let h = self.hostiles[hi].clone();
        self.emit("hostile_hit", attacker,
            &[("hostile", h.id.to_string()),
              ("kind", h.kind.clone()),
              ("damage", format!("{damage:.1}")),
              ("x", h.x.to_string()), ("y", h.y.to_string())]);
        if h.health > 0.0 { return false; }
        self.hostiles.remove(hi);
        let c = self.params.combat.clone();
        let loot: Vec<(&str, i64)> = if h.kind == "raider" {
            vec![("club", c.raider_club_drop),
                 ("standard_battery", c.raider_battery_drop)]
        } else {
            vec![("meat", c.wolf_meat_drop),
                 ("leather", c.wolf_leather_drop)]
        };
        let mut loot_text = vec![];
        for (item, n) in loot {
            if n > 0 {
                self.spawn_item(item, n, h.x, h.y);
                loot_text.push(format!("{item}x{n}"));
            }
        }
        for p in &mut self.pawns {
            if p.attack_target == Some(h.id) {
                p.attack_target = None;
            }
        }
        self.emit("hostile_killed", attacker,
            &[("hostile", h.id.to_string()),
              ("kind", h.kind.clone()),
              ("x", h.x.to_string()), ("y", h.y.to_string()),
              ("loot", loot_text.join(","))]);
        if let Some(raid_id) = h.raid_id {
            if !self.hostiles.iter()
                .any(|q| q.raid_id == Some(raid_id)) {
                if let Some(inc) = self.incidents.iter_mut()
                    .find(|i| i.id == raid_id
                        && i.status == "active") {
                    inc.status = "resolved".into();
                    inc.resolved_tick = Some(self.tick);
                    inc.detail = "repelled".into();
                }
                self.emit("raid_repelled", None,
                    &[("incident", raid_id.to_string())]);
            }
        }
        true
    }
    /// Combat damage to a settler: a body-part injury condition
    /// that accumulates severity + bleeding with every hit, and
    /// downs the pawn (job dropped, undrafted) at the threshold.
    /// Death itself is judged by tick_medical at severity 1.
    pub fn damage_pawn_combat(&mut self, pawn_id: u32,
                              damage: f32, source: &str,
                              attacker_id: u32) {
        let Some(pi) = self.pawns.iter()
            .position(|p| p.id == pawn_id && p.alive) else {
            return };
        let was_downed = self.pawn_downed(&self.pawns[pi]);
        let roll = Self::det_frac(0xB0D1, pawn_id as u64,
            self.tick ^ (attacker_id as u64) << 32);
        let body_part = if roll < 0.10 { "head" }
            else if roll < 0.55 { "torso" }
            else if roll < 0.80 { "arm" } else { "leg" };
        let delta = (damage.max(0.0)
            * self.params.combat.severity_per_damage)
            .clamp(0.0, 1.0);
        self.inflict_condition_part(pawn_id, "injury", delta,
            source, body_part, true);
        if let Some(p) = self.pawns.iter_mut()
            .find(|p| p.id == pawn_id) {
            p.safety = (p.safety - 10.0).max(0.0);
        }
        self.emit("pawn_hit", Some(pawn_id),
            &[("kind", source.to_string()),
              ("hostile", attacker_id.to_string()),
              ("damage", format!("{damage:.1}")),
              ("body_part", body_part.to_string())]);
        let pi = self.pawns.iter()
            .position(|p| p.id == pawn_id).unwrap();
        if !was_downed && self.pawn_downed(&self.pawns[pi]) {
            self.release_job_holds(pi);
            let p = &mut self.pawns[pi];
            p.job = None;
            p.drafted = false;
            p.attack_target = None;
            let (x, y) = (p.x, p.y);
            self.emit("pawn_downed", Some(pawn_id),
                &[("x", x.to_string()), ("y", y.to_string())]);
        }
    }
    fn pawn_attack(&mut self, pi: usize, hostile_id: u32) {
        let (_range, base_damage, cooldown, skill) =
            self.weapon_stats(self.pawns[pi].weapon.as_deref());
        let level = self.pawns[pi].skill_level(skill) as f32;
        let damage = base_damage * (1.0 + level
            * self.params.combat.skill_damage_per_level);
        let pid = self.pawns[pi].id;
        self.pawns[pi].next_attack_tick = self.tick + cooldown;
        self.gain_skill_xp(pi, skill, 10);
        self.damage_hostile(hostile_id, damage, Some(pid));
    }
    fn tick_combat(&mut self) {
        let interval = self.params.combat.raid_interval_ticks;
        if interval > 0 && self.tick >= self.next_raid_tick {
            self.next_raid_tick = self.tick + interval;
            self.spawn_raid();
        }
        if self.hostiles.is_empty() {
            for p in &mut self.pawns { p.attack_target = None; }
            return;
        }
        // settlers: explicit target chases; drafted auto-fire
        for pi in 0..self.pawns.len() {
            if !self.pawns[pi].alive || self.pawns[pi].away
                || self.pawn_downed(&self.pawns[pi]) {
                continue;
            }
            if let Some(tid) = self.pawns[pi].attack_target {
                if !self.hostiles.iter().any(|h| h.id == tid) {
                    self.pawns[pi].attack_target = None;
                }
            }
            let (range, ..) = self.weapon_stats(
                self.pawns[pi].weapon.as_deref());
            let (px, py) = (self.pawns[pi].x, self.pawns[pi].y);
            let dist = |h: &Hostile|
                (h.x - px).abs() + (h.y - py).abs();
            let target = match self.pawns[pi].attack_target {
                Some(tid) => self.hostiles.iter()
                    .find(|h| h.id == tid).map(|h| h.id),
                None if self.pawns[pi].drafted => self.hostiles
                    .iter().filter(|h| dist(h) <= range)
                    .min_by_key(|h| (dist(h), h.id))
                    .map(|h| h.id),
                None => None,
            };
            let Some(tid) = target else { continue };
            let h = self.hostiles.iter()
                .find(|h| h.id == tid).unwrap().clone();
            if dist(&h) > range {
                // chase only on an explicit attack order;
                // drafted auto-fire holds position
                if self.pawns[pi].attack_target == Some(tid) {
                    if let Some((nx, ny)) =
                        self.next_step(px, py, h.x, h.y)
                            .filter(|&(nx, ny)|
                                self.walkable_at(nx, ny)) {
                        self.pawns[pi].x = nx;
                        self.pawns[pi].y = ny;
                    }
                }
                continue;
            }
            if self.tick >= self.pawns[pi].next_attack_tick {
                self.pawn_attack(pi, tid);
            }
        }
        // hostiles: nearest standing settler, move + attack
        for hi in 0..self.hostiles.len() {
            let h = self.hostiles[hi].clone();
            let target = self.pawns.iter()
                .filter(|p| p.alive && !p.away
                    && !self.pawn_downed(p))
                .min_by_key(|p| ((p.x - h.x).abs()
                    + (p.y - h.y).abs(), p.id))
                .map(|p| (p.id, p.x, p.y));
            self.hostiles[hi].target_pawn_id =
                target.map(|(id, ..)| id);
            let Some((pid, tx, ty)) = target else { continue };
            let (_, damage, range, cooldown, move_interval) =
                self.hostile_stats(&h.kind);
            let dist = (tx - h.x).abs() + (ty - h.y).abs();
            if dist <= range {
                if self.tick >= h.next_attack_tick {
                    self.hostiles[hi].next_attack_tick =
                        self.tick + cooldown;
                    self.damage_pawn_combat(pid, damage,
                        &h.kind.clone(), h.id);
                }
            } else if self.tick.saturating_sub(h.last_move_tick)
                    >= move_interval {
                self.hostiles[hi].last_move_tick = self.tick;
                let step = self.next_step(h.x, h.y, tx, ty)
                    .filter(|&(nx, ny)| self.walkable_at(nx, ny))
                    .or_else(|| [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter().map(|(dx, dy)| (h.x + dx, h.y + dy))
                        .filter(|&(nx, ny)| self.walkable_at(nx, ny))
                        .min_by_key(|&(nx, ny)|
                            (tx - nx).abs() + (ty - ny).abs()));
                if let Some((nx, ny)) = step {
                    self.hostiles[hi].x = nx;
                    self.hostiles[hi].y = ny;
                }
            }
        }
    }
    pub fn hostiles_snapshot(&self) -> serde_json::Value {
        serde_json::json!(self.hostiles.iter().map(|h| {
            let (_, damage, range, ..) =
                self.hostile_stats(&h.kind);
            serde_json::json!({
                "id": h.id, "kind": h.kind,
                "x": h.x, "y": h.y,
                "health": h.health, "max_health": h.max_health,
                "hp": h.health, "max_hp": h.max_health,
                "weapon": if h.kind == "raider" {
                    serde_json::json!("club")
                } else { serde_json::Value::Null },
                "damage": damage, "range": range,
                "raid_id": h.raid_id,
                "target_pawn_id": h.target_pawn_id })
        }).collect::<Vec<_>>())
    }

    // ----- seed sharing -----
    pub fn share_code(&self) -> String {
        seed_share_code(self.world_seed)
    }
    /// Seed command: export -> {world_seed, share_code};
    /// import {code|share_code} -> validated {world_seed,
    /// share_code, new_game_required:true} WITHOUT mutating
    /// this sim -- the host starts a new game with that seed
    /// (serve/web/WASM do it in their seed route);
    /// validate {code} -> {valid, world_seed?}.
    pub fn apply_seed_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let op = v["op"].as_str()
            .or_else(|| v["type"].as_str()).unwrap_or("export");
        match op {
            "export" | "seed" => Ok(serde_json::json!({
                "world_seed": self.world_seed,
                "share_code": self.share_code() })),
            "import" => {
                let code = v["code"].as_str()
                    .or_else(|| v["share_code"].as_str())
                    .ok_or("code required")?;
                let seed = parse_seed_share_code(code)?;
                Ok(serde_json::json!({
                    "world_seed": seed,
                    "share_code": seed_share_code(seed),
                    "new_game_required": true }))
            }
            "validate" => {
                let code = v["code"].as_str()
                    .or_else(|| v["share_code"].as_str())
                    .ok_or("code required")?;
                match parse_seed_share_code(code) {
                    Ok(seed) => Ok(serde_json::json!({
                        "valid": true, "world_seed": seed,
                        "share_code": seed_share_code(seed) })),
                    Err(_) => Ok(serde_json::json!({
                        "valid": false })),
                }
            }
            op => Err(format!("unknown seed op {op}")),
        }
    }

    // ----- tutorial (mods/tutorial steps, event driven) -----
    pub fn tutorial_snapshot(&self) -> serde_json::Value {
        let defs = tutorial_defs();
        let done: Vec<bool> = (0..defs.len()).map(|i|
            self.tutorial.done.get(i).copied().unwrap_or(false))
            .collect();
        let current = done.iter().position(|d| !d)
            .unwrap_or(defs.len());
        let done_all = self.tutorial.skipped
            || done.iter().all(|d| *d);
        let steps: Vec<serde_json::Value> = defs.iter()
            .enumerate().map(|(i, st)| serde_json::json!({
                "id": st.id, "text_key": st.text_key,
                "text": self.locale.tr(&st.text_key),
                "done": done[i] })).collect();
        let body = if done_all { String::new() } else {
            self.locale.tr(&defs[current].text_key) };
        serde_json::json!({
            "steps": steps,
            "current": current,
            "step_index": current,
            "total": defs.len(),
            "done_all": done_all,
            "done": done_all,
            "skipped": self.tutorial.skipped,
            "active": !done_all,
            "body": body, "text": body })
    }
    /// Tutorial command: skip | reset | status. Reset re-arms
    /// every step and only counts events from now on.
    pub fn apply_tutorial_cmd(&mut self, v: &serde_json::Value)
        -> Result<serde_json::Value, String> {
        let op = v["op"].as_str()
            .or_else(|| v["type"].as_str()).unwrap_or("status");
        match op {
            "skip" => {
                self.tutorial.skipped = true;
                self.tutorial.pending_events.clear();
                self.tutorial.seen_events = self.events.len();
                self.emit("tutorial_skipped", None, &[]);
                Ok(self.tutorial_snapshot())
            }
            "reset" => {
                self.tutorial.done =
                    vec![false; tutorial_defs().len()];
                self.tutorial.skipped = false;
                self.tutorial.pending_events.clear();
                self.tutorial.seen_events = self.events.len();
                self.emit("tutorial_reset", None, &[]);
                Ok(self.tutorial_snapshot())
            }
            "status" | "tutorial" => Ok(self.tutorial_snapshot()),
            op => Err(format!("unknown tutorial op {op}")),
        }
    }
    fn tick_tutorial(&mut self) {
        let defs = tutorial_defs();
        if self.tutorial.done.len() != defs.len() {
            self.tutorial.done.resize(defs.len(), false);
        }
        if self.tutorial.skipped
            || self.tutorial.done.iter().all(|d| *d) {
            self.tutorial.pending_events.clear();
            self.tutorial.seen_events = self.events.len();
            return;
        }
        let from = self.tutorial.seen_events
            .min(self.events.len());
        let mut new_events: Vec<(String,
            BTreeMap<String, String>)> =
            std::mem::take(&mut self.tutorial.pending_events)
                .into_iter()
                .map(|e| (e.kind, e.params)).collect();
        new_events.extend(self.events[from..].iter()
            .map(|e| (e.kind.clone(), e.params.clone())));
        self.tutorial.seen_events = self.events.len();
        let mut completed = vec![];
        for (kind, params) in &new_events {
            for (i, st) in defs.iter().enumerate() {
                if !self.tutorial.done[i]
                    && *kind == st.event_kind
                    && st.event_params.iter().all(|(k, v)|
                        params.get(k) == Some(v)) {
                    self.tutorial.done[i] = true;
                    completed.push(st.id.clone());
                }
            }
        }
        for id in completed {
            self.emit("tutorial_step_completed", None,
                &[("step", id)]);
        }
        if self.tutorial.done.iter().all(|d| *d) {
            self.emit("tutorial_completed", None, &[]);
        }
    }

    // ----- expedition live map preview (skeleton) -----
    /// Party progress 0..1 across the whole expedition; while
    /// returning it walks back from the recall anchor.
    pub fn expedition_party_progress(&self, e: &Expedition)
        -> f32 {
        if e.status == "completed" {
            return if e.recall_tick.is_some() { 0.0 } else { 1.0 };
        }
        if e.status == "returning" {
            let total = (self.params.expedition.travel_ticks / 2)
                .max(1) as f32;
            let remaining = e.eta_tick.saturating_sub(self.tick)
                as f32;
            return (e.recall_progress
                * (remaining / total).clamp(0.0, 1.0))
                .clamp(0.0, 1.0);
        }
        let total = e.eta_tick.saturating_sub(e.depart_tick)
            .max(1) as f32;
        ((self.tick.saturating_sub(e.depart_tick)) as f32 / total)
            .clamp(0.0, 1.0)
    }
    /// Deterministic 40x40 destination preview from the
    /// expedition seed: terrain codes (same scheme as the home
    /// map), resource markers, and the party position advanced
    /// by expedition progress along a seed-derived path.
    /// Derived, not stored: seed + depart/eta/status in the
    /// save reproduce it exactly after load.
    pub fn expedition_map_preview(&self, e: &Expedition)
        -> serde_json::Value {
        let (w, h) = (40i32, 40i32);
        let mut rng = Rng::new(e.seed ^ 0xE9E0_5EED);
        let mut terrain = vec![Terrain::Grass; (w * h) as usize];
        let blob = |terrain: &mut Vec<Terrain>, rng: &mut Rng,
                    kind: Terrain, n: usize| {
            for _ in 0..n {
                let (mut x, mut y) = (rng.below(w as u64) as i32,
                    rng.below(h as u64) as i32);
                for _ in 0..(6 + rng.below(14)) {
                    terrain[(y * w + x) as usize] = kind;
                    x = (x + rng.below(3) as i32 - 1)
                        .clamp(0, w - 1);
                    y = (y + rng.below(3) as i32 - 1)
                        .clamp(0, h - 1);
                }
            }
        };
        blob(&mut terrain, &mut rng, Terrain::Dirt, 10);
        blob(&mut terrain, &mut rng, Terrain::Sand, 3);
        blob(&mut terrain, &mut rng, Terrain::ShallowWater, 3);
        blob(&mut terrain, &mut rng, Terrain::DeepWater, 1);
        // party path: west edge -> east edge, seed phase sine
        let phase = (e.seed % 628) as f32 / 100.0;
        let path_y = |x: i32| -> i32 {
            (20.0 + 4.0 * ((x as f32) * 0.22 + phase).sin())
                .round() as i32
        };
        for x in 0..w {
            let y = path_y(x).clamp(0, h - 1);
            terrain[(y * w + x) as usize] = Terrain::Dirt;
        }
        let kinds: Vec<String> = {
            let map_kinds = self.maps.iter()
                .find(|m| m.id == e.map_id)
                .map(|m| m.known_resources.clone())
                .unwrap_or_default();
            if map_kinds.is_empty() {
                vec!["wood".into(), "food".into(),
                     "stone".into(), "herb".into()]
            } else { map_kinds }
        };
        let mut resources = vec![];
        let mut guard = 0;
        while resources.len() < 20 && guard < 400 {
            guard += 1;
            let x = rng.below(w as u64) as i32;
            let y = rng.below(h as u64) as i32;
            if terrain[(y * w + x) as usize]
                == Terrain::DeepWater { continue; }
            let kind = kinds[(rng.below(kinds.len() as u64))
                as usize].clone();
            resources.push(serde_json::json!({
                "x": x, "y": y, "kind": kind }));
        }
        let progress = self.expedition_party_progress(e);
        let party_x = (progress * (w - 1) as f32).round() as i32;
        serde_json::json!({
            "w": w, "h": h,
            "terrain": terrain.iter().map(|t| t.code())
                .collect::<Vec<_>>(),
            "resources": resources,
            "party": {"x": party_x,
                      "y": path_y(party_x).clamp(0, h - 1)},
            "destination": {"x": w - 1,
                            "y": path_y(w - 1).clamp(0, h - 1)},
            "biome": e.biome, "seed": e.seed,
            "progress": progress })
    }
}

/// Tutorial step definitions from mods/tutorial (embedded;
/// parsed once).
pub fn tutorial_defs() -> &'static [TutorialStep] {
    static DEFS: std::sync::OnceLock<Vec<TutorialStep>> =
        std::sync::OnceLock::new();
    DEFS.get_or_init(|| serde_json::from_str(
        include_str!("../../mods/tutorial/tutorial.json"))
        .unwrap_or_default())
}

/// Seed share code: "NUWA1-<seed>-<4 hex checksum>".
fn seed_checksum(seed: u64) -> u16 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in b"NUWA1".iter().chain(seed.to_le_bytes().iter()) {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    ((h >> 32) ^ h) as u16
}
pub fn seed_share_code(seed: u64) -> String {
    format!("NUWA1-{seed}-{:04x}", seed_checksum(seed))
}
/// Parse + validate a share code (checksum must match).
/// Plain numeric seeds are NOT share codes and are rejected,
/// so a typo can never silently start the wrong world.
pub fn parse_seed_share_code(code: &str) -> Result<u64, String> {
    let parts: Vec<&str> = code.trim().split('-').collect();
    if parts.len() != 3 || parts[0] != "NUWA1" {
        return Err("invalid share code".into());
    }
    let seed: u64 = parts[1].parse()
        .map_err(|_| "invalid share code seed".to_string())?;
    let checksum = u16::from_str_radix(parts[2], 16)
        .map_err(|_| "invalid share code checksum".to_string())?;
    if checksum != seed_checksum(seed) {
        return Err("share code checksum mismatch".into());
    }
    Ok(seed)
}
pub fn validate_seed_share_code(code: &str) -> bool {
    parse_seed_share_code(code).is_ok()
}

// ---------- WASM exports (GitHub Pages static hosting) ----------
#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use std::sync::Mutex;
    static SIM: Mutex<Option<Sim>> = Mutex::new(None);
    static OUT: Mutex<String> = Mutex::new(String::new());

    fn fresh_sim(seed: u64, keep: Option<&Sim>) -> Sim {
        let mut sim = Sim::new(seed);
        sim.locale = Locale::new("zh-Hant");
        let _ = sim.locale.load(include_str!("../locales/zh-Hant.json"));
        let _ = sim.locale.load(include_str!("../../mods/characters/locales/zh-Hant.json"));
        let _ = sim.locale.load(include_str!("../../mods/tutorial/locales/zh-Hant.json"));
        let _ = sim.locale.load_fallback(include_str!("../locales/en.json"));
        let _ = sim.load_mod_actions(include_str!("../../mods/survival-workshop/actions.json"));
        let _ = sim.load_characters(include_str!("../../mods/characters/characters.json"));
        for i in 0..8 { let _ = sim.apply_l3_direction(i, &MockL3); }
        if let Some(old) = keep {
            sim.ai_config = old.ai_config.clone();
            sim.save_settings = old.save_settings.clone();
        }
        sim
    }
    #[no_mangle] pub extern "C" fn nuwa_init() {
        *SIM.lock().unwrap() = Some(fresh_sim(42, None));
        *PREV_SNAP.lock().unwrap() = None;
    }
    #[no_mangle] pub extern "C" fn nuwa_step(n: u32) {
        if let Some(sim) = SIM.lock().unwrap().as_mut() { for _ in 0..n { sim.step(); } }
    }
    static SENT_FULL: Mutex<bool> = Mutex::new(false);
    #[no_mangle] pub extern "C" fn nuwa_snapshot_ptr() -> *const u8 {
        let mut out = OUT.lock().unwrap();
        let mut guard = SIM.lock().unwrap();
        *out = match guard.as_mut() {
            Some(s) => {
                let cur = s.snapshot();
                *PREV_SNAP.lock().unwrap() = Some(cur.clone());
                cur.to_string()
            }
            None => String::new(),
        };
        out.as_ptr()
    }
    /// Diff variant: full first call, then field-level diffs against
    /// the last snapshot handed to JS (same format as serve/web).
    /// Read with nuwa_snapshot_len() like the full variant.
    static PREV_SNAP: Mutex<Option<serde_json::Value>> = Mutex::new(None);
    #[no_mangle] pub extern "C" fn nuwa_snapshot_diff_ptr() -> *const u8 {
        let mut out = OUT.lock().unwrap();
        let mut guard = SIM.lock().unwrap();
        *out = match guard.as_mut() {
            Some(s) => {
                let cur = s.snapshot();
                let mut prev = PREV_SNAP.lock().unwrap();
                let (payload, _) = crate::snapshot_payload(
                    prev.as_ref(), &cur);
                *prev = Some(cur);
                payload.to_string()
            }
            None => String::new(),
        };
        out.as_ptr()
    }
    #[no_mangle] pub extern "C" fn nuwa_snapshot_len() -> usize { OUT.lock().unwrap().len() }
    /// Last command result (save export/import/settings) for Pages JS.
    #[no_mangle] pub extern "C" fn nuwa_out_ptr() -> *const u8 {
        OUT.lock().unwrap().as_ptr()
    }
    #[no_mangle] pub extern "C" fn nuwa_out_len() -> usize {
        OUT.lock().unwrap().len()
    }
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
            Some("tech") => { let _ = sim.choose_tech(v["id"].as_str().unwrap_or("")); }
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
            Some("save") => {
                // result (export data / meta / error) goes to OUT;
                // Pages JS reads it via nuwa_out_ptr/len
                let r = sim.apply_save_cmd(&v);
                *OUT.lock().unwrap() = match r {
                    Ok(extra) => serde_json::json!(
                        {"ok": true, "result": extra}).to_string(),
                    Err(e) => serde_json::json!(
                        {"ok": false, "error": e}).to_string(),
                };
            }
            Some("mission") => {
                let r = sim.apply_mission_cmd(&v);
                *OUT.lock().unwrap() = match r {
                    Ok(extra) => serde_json::json!(
                        {"ok": true, "result": extra}).to_string(),
                    Err(e) => serde_json::json!(
                        {"ok": false, "error": e}).to_string(),
                };
            }
            Some("dialogue") => { let _ = sim.apply_dialogue_cmd(&v); }
            Some("trade") | Some("animal") | Some("faction")
            | Some("leader") | Some("rescue")
            | Some("expedition") | Some("incident")
            | Some("pawn") => {
                let r = match v["type"].as_str().unwrap_or("") {
                    "trade" => sim.apply_trade_cmd(&v),
                    "animal" => sim.apply_animal_cmd(&v),
                    "leader" => sim.apply_leader_cmd(&v),
                    "rescue" => sim.apply_pawn_cmd(
                        &serde_json::json!({"type": "rescue",
                            "pawn_id": v["pawn_id"],
                            "rescuer_id": v["rescuer_id"]})),
                    "expedition" => sim.apply_expedition_cmd(&v),
                    "incident" => sim.apply_incident_cmd(&v),
                    "pawn" => sim.apply_pawn_cmd(&v),
                    _ => sim.apply_faction_cmd(&v),
                };
                *OUT.lock().unwrap() = match r {
                    Ok(extra) => serde_json::json!(
                        {"ok": true, "result": extra}).to_string(),
                    Err(e) => serde_json::json!(
                        {"ok": false, "error": e}).to_string(),
                };
            }
            Some("combat") | Some("tutorial") => {
                let r = if v["type"].as_str() == Some("combat") {
                    sim.apply_combat_cmd(&v)
                } else { sim.apply_tutorial_cmd(&v) };
                *OUT.lock().unwrap() = match r {
                    Ok(extra) => serde_json::json!(
                        {"ok": true, "result": extra}).to_string(),
                    Err(e) => serde_json::json!(
                        {"ok": false, "error": e}).to_string(),
                };
            }
            Some("seed") => {
                // import returns the seed; the host (here) starts
                // a new game with it, preserving AI/save settings
                let r = sim.apply_seed_cmd(&v);
                let imported = if v["op"].as_str() == Some("import") {
                    r.as_ref().ok()
                        .and_then(|x| x["world_seed"].as_u64())
                } else { None };
                *OUT.lock().unwrap() = match &r {
                    Ok(extra) => serde_json::json!(
                        {"ok": true, "result": extra}).to_string(),
                    Err(e) => serde_json::json!(
                        {"ok": false, "error": e}).to_string(),
                };
                if let Some(seed) = imported {
                    let new = fresh_sim(seed, Some(sim));
                    *sim = new;
                }
            }
            Some("new_game") => {
                let seed = v["seed"].as_u64().unwrap_or(42);
                let new = fresh_sim(seed, Some(sim));
                *sim = new;
                *OUT.lock().unwrap() = serde_json::json!(
                    {"ok": true, "result": {"world_seed": seed,
                     "share_code": seed_share_code(seed)}})
                    .to_string();
            }
            Some("draft") | Some("medical_policy") => {
                let _ = sim.apply_pawn_cmd(&v); }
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
            "weather": self.weather_snapshot(),
            "stock": self.stock_map(),
            "pawns": self.snapshot()["pawns"].clone(),
            "hostiles": self.hostiles_snapshot(),
            "tutorial": self.tutorial_snapshot(),
            "world_seed": self.world_seed,
            "share_code": self.share_code(),
            "items": self.items, "blueprints": self.blueprints,
            "new_events": ev, "new_decisions": dec,
        })
    }
}

// ---------- field-level snapshot diff (client bandwidth) ----------
// Full snapshot is ~580KB (terrain+tiles alone are 20k numbers) and
// hosts pushed it every 200ms. Hosts now keep the last snapshot sent
// to each client and send this diff instead; clients merge it into
// their retained full snapshot. Format:
//   {"diff":true,"base_tick":N,"tick":M,
//    "set":{key: whole new value for changed scalar/object/array},
//    "unset":[removed keys],
//    "arr":{key:[[index,value],...]}   // same-length primitive arrays
//    "keyed":{key:{"upsert":[entry...],"remove":[identity...]}}}
// Keyed arrays are entity lists whose entries have a stable identity
// (id, or x,y cell); only changed entries travel. Merge preserves
// existing entry order, appends new entries, splices removed ones.
fn diff_identity(field: &str, e: &serde_json::Value) -> Option<String> {
    match field {
        "objects" | "zones" | "resources" | "crops" => Some(format!(
            "{},{}", e.get("x")?.as_i64()?, e.get("y")?.as_i64()?)),
        "pawns" | "items" | "blueprints" | "animals" | "hostiles"
        | "bills" | "incidents" | "expeditions" | "missions" =>
            e.get("id").map(|v| v.to_string()),
        _ => None,
    }
}

pub fn snapshot_diff_from(prev: &serde_json::Value,
                          cur: &serde_json::Value) -> serde_json::Value {
    let (po, co) = match (prev.as_object(), cur.as_object()) {
        (Some(a), Some(b)) => (a, b),
        _ => return serde_json::json!({"diff": true,
            "base_tick": prev.get("tick"), "tick": cur.get("tick"),
            "set": cur}),
    };
    let mut set = serde_json::Map::new();
    let mut arr = serde_json::Map::new();
    let mut keyed = serde_json::Map::new();
    let mut unset: Vec<serde_json::Value> = vec![];
    for k in po.keys() {
        if !co.contains_key(k) { unset.push(serde_json::json!(k)); }
    }
    for (k, cv) in co {
        let pv = po.get(k);
        if pv == Some(cv) { continue; }
        // same-length primitive arrays (terrain/tiles): index changes
        if let (Some(pa), Some(ca)) = (pv.and_then(|v| v.as_array()),
                                       cv.as_array()) {
            if pa.len() == ca.len() && ca.iter().all(|v| !v.is_object()
                    && !v.is_array()) {
                let changes: Vec<serde_json::Value> = pa.iter().zip(ca)
                    .enumerate().filter(|(_, (a, b))| a != b)
                    .map(|(i, (_, b))| serde_json::json!([i, b]))
                    .collect();
                if !changes.is_empty() {
                    arr.insert(k.clone(), serde_json::Value::Array(changes));
                }
                continue;
            }
            // keyed entity arrays: upsert changed, remove vanished
            if diff_identity(k, &serde_json::json!({"id":0,"x":0,"y":0}))
                    .is_some()
                && ca.iter().all(|e| diff_identity(k, e).is_some())
                && pa.iter().all(|e| diff_identity(k, e).is_some()) {
                let pmap: BTreeMap<String, &serde_json::Value> = pa.iter()
                    .map(|e| (diff_identity(k, e).unwrap(), e)).collect();
                let cids: std::collections::BTreeSet<String> = ca.iter()
                    .map(|e| diff_identity(k, e).unwrap()).collect();
                let upsert: Vec<serde_json::Value> = ca.iter()
                    .filter(|e| pmap.get(&diff_identity(k, e).unwrap())
                        != Some(e))
                    .cloned().collect();
                let remove: Vec<serde_json::Value> = pmap.keys()
                    .filter(|id| !cids.contains(*id))
                    .map(|id| serde_json::json!(id)).collect();
                if !upsert.is_empty() || !remove.is_empty() {
                    keyed.insert(k.clone(), serde_json::json!({
                        "upsert": upsert, "remove": remove}));
                }
                continue;
            }
        }
        set.insert(k.clone(), cv.clone());
    }
    serde_json::json!({"diff": true, "base_tick": prev.get("tick"),
        "tick": cur.get("tick"), "set": set, "unset": unset,
        "arr": arr, "keyed": keyed})
}

/// Merge a diff produced by snapshot_diff_from into the retained full
/// snapshot. Clients (JS/GDScript) implement the same merge; this is
/// the reference implementation the tests round-trip against.
pub fn apply_snapshot_diff(base: &serde_json::Value,
                           diff: &serde_json::Value) -> serde_json::Value {
    let mut out = base.clone();
    let Some(obj) = out.as_object_mut() else { return out };
    if let Some(set) = diff.get("set").and_then(|v| v.as_object()) {
        for (k, v) in set { obj.insert(k.clone(), v.clone()); }
    }
    if let Some(unset) = diff.get("unset").and_then(|v| v.as_array()) {
        for k in unset {
            if let Some(k) = k.as_str() { obj.remove(k); }
        }
    }
    if let Some(arr) = diff.get("arr").and_then(|v| v.as_object()) {
        for (k, changes) in arr {
            if let (Some(a), Some(ch)) = (obj.get_mut(k)
                    .and_then(|v| v.as_array_mut()), changes.as_array()) {
                for c in ch {
                    if let (Some(i), Some(v)) = (c[0].as_u64(), c.get(1)) {
                        if (i as usize) < a.len() { a[i as usize] = v.clone(); }
                    }
                }
            }
        }
    }
    if let Some(keyed) = diff.get("keyed").and_then(|v| v.as_object()) {
        for (k, d) in keyed {
            let Some(a) = obj.get_mut(k).and_then(|v| v.as_array_mut())
                else { continue };
            if let Some(rm) = d.get("remove").and_then(|v| v.as_array()) {
                let rm: std::collections::BTreeSet<&str> = rm.iter()
                    .filter_map(|v| v.as_str()).collect();
                a.retain(|e| diff_identity(k, e)
                    .map_or(true, |id| !rm.contains(id.as_str())));
            }
            if let Some(up) = d.get("upsert").and_then(|v| v.as_array()) {
                for e in up {
                    let id = diff_identity(k, e);
                    match a.iter_mut().find(|x| diff_identity(k, x) == id) {
                        Some(slot) => *slot = e.clone(),
                        None => a.push(e.clone()),
                    }
                }
            }
        }
    }
    if let Some(t) = diff.get("tick") {
        obj.insert("tick".into(), t.clone());
    }
    out
}

/// Host helper: diff against the last snapshot sent to this client,
/// or the full snapshot when there is no base / the diff is not
/// actually smaller (world reset, load, seed import...).
/// Returns (payload, is_diff).
pub fn snapshot_payload(prev: Option<&serde_json::Value>,
                        cur: &serde_json::Value)
                        -> (serde_json::Value, bool) {
    if let Some(prev) = prev {
        let d = snapshot_diff_from(prev, cur);
        if d.to_string().len() * 5 < cur.to_string().len() * 3 {
            return (d, true);
        }
    }
    (cur.clone(), false)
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
    #[serde(default)] pub mood: MoodParams,
    #[serde(default)] pub indoor: IndoorParams,
    #[serde(default)] pub events: EventParams,
    #[serde(default)] pub power: PowerParams,
    #[serde(default)] pub weather: WeatherParams,
    #[serde(default)] pub gear: GearParams,
    #[serde(default)] pub skills: SkillParams,
    #[serde(default)] pub medical: MedicalParams,
    #[serde(default)] pub trade: TradeParams,
    #[serde(default)] pub animals: AnimalParams,
    #[serde(default)] pub factions: FactionParams,
    #[serde(default)] pub expedition: ExpeditionParams,
    #[serde(default)] pub combat: CombatParams,
}
/// Combat (params.json "combat"): weapon range (Manhattan) /
/// damage / cooldown, hostile stats, raid cadence and loot, and
/// how damage becomes a bleeding body-part condition + downed.
/// All tunable; old params files parse via serde default.
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct CombatParams {
    pub club_range: i32, pub club_damage: f32,
    pub club_cooldown_ticks: u64,
    pub bow_range: i32, pub bow_damage: f32,
    pub bow_cooldown_ticks: u64,
    pub unarmed_range: i32, pub unarmed_damage: f32,
    pub unarmed_cooldown_ticks: u64,
    /// Damage bonus per weapon skill level (melee / shooting):
    /// damage *= 1 + level * this.
    pub skill_damage_per_level: f32,
    pub wolf_health: f32, pub wolf_damage: f32,
    pub wolf_range: i32, pub wolf_cooldown_ticks: u64,
    pub wolf_move_interval_ticks: u64,
    pub raider_health: f32, pub raider_damage: f32,
    pub raider_range: i32, pub raider_cooldown_ticks: u64,
    pub raider_move_interval_ticks: u64,
    /// Raid scheduler: first raid one interval after start,
    /// then every interval. 0 disables scheduled raids.
    pub raid_interval_ticks: u64,
    pub raid_wolf_count: usize, pub raid_raider_count: usize,
    /// Condition severity gained per point of damage taken.
    pub severity_per_damage: f32,
    /// Bleeding rate (severity/day) per severity gained.
    pub bleeding_per_severity: f32,
    /// Max condition severity at/above which a pawn is downed.
    pub downed_severity: f32,
    pub wolf_meat_drop: i64, pub wolf_leather_drop: i64,
    pub raider_battery_drop: i64, pub raider_club_drop: i64,
}
impl Default for CombatParams { fn default() -> Self { CombatParams {
    club_range: 1, club_damage: 14.0, club_cooldown_ticks: 45,
    bow_range: 12, bow_damage: 11.0, bow_cooldown_ticks: 90,
    unarmed_range: 1, unarmed_damage: 5.0,
    unarmed_cooldown_ticks: 40,
    skill_damage_per_level: 0.04,
    wolf_health: 45.0, wolf_damage: 8.0, wolf_range: 1,
    wolf_cooldown_ticks: 60, wolf_move_interval_ticks: 6,
    raider_health: 90.0, raider_damage: 12.0, raider_range: 1,
    raider_cooldown_ticks: 55, raider_move_interval_ticks: 8,
    raid_interval_ticks: 7200,
    raid_wolf_count: 2, raid_raider_count: 1,
    severity_per_damage: 0.01, bleeding_per_severity: 0.6,
    downed_severity: 0.65,
    wolf_meat_drop: 2, wolf_leather_drop: 1,
    raider_battery_drop: 2, raider_club_drop: 1 } } }
/// Expeditions (params.json "expedition"): multi-map skeleton
/// travel time / supplies / findings. Destination maps are
/// generated sites, not live simulations yet.
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct ExpeditionParams {
    pub travel_ticks: u64,
    pub explore_ticks: u64,
    pub max_members: usize,
    pub food_per_member: i64,
    pub water_per_member: i64,
}
impl Default for ExpeditionParams { fn default() -> Self { ExpeditionParams {
    travel_ticks: 1800, explore_ticks: 1800, max_members: 3,
    food_per_member: 2, water_per_member: 2 } } }
/// Skill XP (params.json "skills"): XP per work tick by passion,
/// level threshold curve, daily XP decay (no de-levelling).
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct SkillParams {
    pub xp_per_work_tick: f32,
    pub passion_xp_multiplier: [f32; 3],
    pub xp_base_needed: f32,
    pub xp_needed_per_level: f32,
    pub daily_xp_decay: f32,
}
impl Default for SkillParams { fn default() -> Self { SkillParams {
    xp_per_work_tick: 0.35,
    passion_xp_multiplier: [1.0, 1.5, 2.5],
    xp_base_needed: 100.0, xp_needed_per_level: 50.0,
    daily_xp_decay: 0.01 } } }
/// Medical (params.json "medical"): condition progression,
/// bed-rest threshold, tend quality and medicine bonuses.
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct MedicalParams {
    pub bed_rest_severity: f32,
    pub treat_work: u32,
    pub recovery_per_day: f32,
    pub bed_rest_recovery_multiplier: f32,
    pub untreated_worsen_per_day: f32,
    pub illness_daily_chance: f32,
    pub work_accident_chance: f32,
    pub herb_quality_bonus: f32,
    pub medicine_quality_bonus: f32,
    pub advanced_quality_bonus: f32,
    pub pain_mood_per_severity: f32,
    #[serde(default = "default_rescue_work")] pub rescue_work: u32,
    #[serde(default = "default_install_work")] pub install_work: u32,
    #[serde(default = "default_prosthetic_bonus")]
    pub prosthetic_work_bonus: f32,
    #[serde(default = "default_prosthetic_bonus")]
    pub prosthetic_move_bonus: f32,
    #[serde(default = "default_implant_bonus")]
    pub implant_research_bonus: f32,
}
fn default_install_work() -> u32 { 90 }
fn default_prosthetic_bonus() -> f32 { 0.15 }
fn default_implant_bonus() -> f32 { 0.25 }
fn default_rescue_work() -> u32 { 20 }
impl Default for MedicalParams { fn default() -> Self { MedicalParams {
    bed_rest_severity: 0.45, treat_work: 60,
    recovery_per_day: 0.22, bed_rest_recovery_multiplier: 1.8,
    untreated_worsen_per_day: 0.08, illness_daily_chance: 0.012,
    work_accident_chance: 0.002, herb_quality_bonus: 0.08,
    medicine_quality_bonus: 0.22, advanced_quality_bonus: 0.38,
    pain_mood_per_severity: 18.0, rescue_work: 20, install_work: 90,
    prosthetic_work_bonus: 0.15, prosthetic_move_bonus: 0.15,
    implant_research_bonus: 0.25 } } }
/// Trade caravan (params.json "trade"): visit cadence and the
/// sell-price fraction of the buy price (standard batteries).
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct TradeParams {
    pub first_arrival_ticks: u64,
    pub interval_ticks: u64,
    pub stay_ticks: u64,
    pub sell_price_factor: f32,
    pub price_fluctuation: f32,
    #[serde(default = "default_remote_markup")]
    pub remote_markup: f32,
    #[serde(default = "default_remote_fee")] pub remote_fee: i64,
    #[serde(default = "default_remote_delivery")]
    pub remote_delivery_ticks: u64,
    #[serde(default = "default_relay_factor")]
    pub relay_delivery_factor: f32,
    #[serde(default = "default_relay_factor")]
    pub relay_fee_factor: f32,
}
fn default_remote_markup() -> f32 { 1.35 }
fn default_remote_fee() -> i64 { 2 }
fn default_remote_delivery() -> u64 { 3600 }
fn default_relay_factor() -> f32 { 0.6 }
impl Default for TradeParams { fn default() -> Self { TradeParams {
    first_arrival_ticks: 1800, interval_ticks: 10800,
    stay_ticks: 3600, sell_price_factor: 0.6,
    price_fluctuation: 0.3, remote_markup: 1.35, remote_fee: 2,
    remote_delivery_ticks: 3600, relay_delivery_factor: 0.6,
    relay_fee_factor: 0.6 } } }
/// Animals (params.json "animals").
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct AnimalParams {
    pub move_interval_ticks: u64,
    pub product_interval_ticks: u64,
    pub tame_work: u32,
    pub tame_food_cost: i64,
    pub pet_belonging_per_tick: f32,
    pub pet_radius: i32,
    #[serde(default = "default_hunt_work")] pub hunt_work: u32,
    #[serde(default = "default_slaughter_work")]
    pub slaughter_work: u32,
    #[serde(default = "default_hunt_damage")]
    pub hunt_base_damage: f32,
    #[serde(default = "default_hunt_hit")]
    pub hunt_base_hit_chance: f32,
}
fn default_hunt_work() -> u32 { 45 }
fn default_slaughter_work() -> u32 { 50 }
fn default_hunt_damage() -> f32 { 38.0 }
fn default_hunt_hit() -> f32 { 0.62 }
impl Default for AnimalParams { fn default() -> Self { AnimalParams {
    move_interval_ticks: 45, product_interval_ticks: 3600,
    tame_work: 60, tame_food_cost: 1,
    pet_belonging_per_tick: 0.01, pet_radius: 4,
    hunt_work: 45, slaughter_work: 50, hunt_base_damage: 38.0,
    hunt_base_hit_chance: 0.62 } } }
/// Faction demands (params.json "factions").
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct FactionParams {
    pub check_interval_ticks: u64,
    pub demand_deadline_ticks: u64,
    pub min_members: usize,
    pub grievance_threshold: f32,
    pub fulfilled_trust: f32,
    pub refused_trust: f32,
    pub expired_trust: f32,
}
impl Default for FactionParams { fn default() -> Self { FactionParams {
    check_interval_ticks: 3600, demand_deadline_ticks: 7200,
    min_members: 2, grievance_threshold: 18.0,
    fulfilled_trust: 8.0, refused_trust: -8.0,
    expired_trust: -6.0 } } }
/// Weather (params.json "weather"): seasonal kind chances,
/// temperature deltas, and effect factors. Old params files
/// without the group parse via serde default.
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct WeatherParams {
    pub change_interval_min_ticks: u64,
    pub change_interval_max_ticks: u64,
    pub spring_rain_chance: f32, pub summer_rain_chance: f32,
    pub autumn_rain_chance: f32, pub winter_rain_chance: f32,
    pub spring_snow_chance: f32, pub summer_snow_chance: f32,
    pub autumn_snow_chance: f32, pub winter_snow_chance: f32,
    pub wind_chance: f32,
    pub clear_temp_delta: f32, pub rain_temp_delta: f32,
    pub snow_temp_delta: f32, pub wind_temp_delta: f32,
    pub rain_move_factor: f32, pub snow_move_factor: f32,
    pub wind_move_factor: f32,
    pub rain_mood: f32, pub snow_mood: f32, pub wind_mood: f32,
    pub rain_crop_growth_factor: f32,
    pub snow_crop_growth_factor: f32,
    pub wind_crop_growth_factor: f32,
    pub rain_fire_spread_factor: f32,
    pub snow_fire_spread_factor: f32,
    pub wind_fire_spread_factor: f32,
    pub base_wind_speed: f32, pub wind_weather_speed: f32,
}
impl Default for WeatherParams { fn default() -> Self { WeatherParams {
    change_interval_min_ticks: 600,
    change_interval_max_ticks: 1800,
    spring_rain_chance: 0.25, summer_rain_chance: 0.35,
    autumn_rain_chance: 0.3, winter_rain_chance: 0.05,
    spring_snow_chance: 0.02, summer_snow_chance: 0.0,
    autumn_snow_chance: 0.05, winter_snow_chance: 0.4,
    wind_chance: 0.15,
    clear_temp_delta: 0.0, rain_temp_delta: -2.0,
    snow_temp_delta: -4.0, wind_temp_delta: -1.0,
    rain_move_factor: 0.8, snow_move_factor: 0.65,
    wind_move_factor: 0.9,
    rain_mood: -4.0, snow_mood: -3.0, wind_mood: -2.0,
    rain_crop_growth_factor: 1.25,
    snow_crop_growth_factor: 0.5,
    wind_crop_growth_factor: 1.0,
    rain_fire_spread_factor: 0.3,
    snow_fire_spread_factor: 0.2,
    wind_fire_spread_factor: 1.8,
    base_wind_speed: 2.0, wind_weather_speed: 10.0 } } }
/// Gear/load (params.json "gear"): carry capacity fallback (a
/// pawn's Attributes.carry_kg wins when present) and per-item
/// weights for the Inspector load readout. Unknown items weigh
/// 1 kg. Clothing/weapon systems do not exist yet, so gear
/// clothing/weapon snapshot fields stay null (never faked).
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct GearParams {
    pub default_carry_kg: f32,
    pub furniture_kg: f32,
    pub item_kg: BTreeMap<String, f32>,
}
fn default_item_kg() -> BTreeMap<String, f32> {
    [("food", 0.5), ("preserved_food", 0.5), ("potato", 0.3),
     ("rice", 0.3), ("herb", 0.1), ("medicine", 0.2),
     ("advanced_medicine", 0.2), ("wood", 2.0), ("plank", 1.5),
     ("stone", 3.0), ("stone_block", 4.0), ("iron_ore", 3.0),
     ("gold_ore", 3.0), ("coal", 1.5), ("scrap_metal", 2.5),
     ("parts", 1.0), ("steel", 3.0), ("raw_water", 1.0),
     ("clean_water", 1.0), ("saw", 1.5), ("pot", 1.0),
     ("wrench", 0.8), ("standard_battery", 0.5), ("egg", 0.1),
     ("milk", 0.5), ("wool", 0.3), ("meal", 0.5),
     ("cheese", 0.4), ("meat", 0.6), ("leather", 0.8),
     ("cloth", 0.4), ("clothing", 1.0),
     ("leather_clothing", 1.2), ("club", 1.2), ("bow", 1.0),
     ("prosthetic_arm", 2.0), ("prosthetic_leg", 2.5),
     ("neural_implant", 0.3)]
        .iter().map(|(k, v)| (k.to_string(), *v)).collect()
}
impl Default for GearParams { fn default() -> Self { GearParams {
    default_carry_kg: 35.0, furniture_kg: 15.0,
    item_kg: default_item_kg() } } }
/// Physical power (Hu 2026-12-29): generation/capacity come from
/// actual solar/wind/wood-generator/battery entities. No abstract
/// formula and no wiring grid in the basic model; outage disables
/// terminals/relays/lamps/heaters. params.json "power".
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct PowerParams {
    pub solar_output: f64,
    pub wind_output: f64,
    pub wood_generator_output: f64,
    pub battery_capacity: f64,
    pub terminal_use: f64,
    pub relay_use: f64,
    pub lamp_use: f64,
    pub heater_use: f64,
    pub robot_use: f64,
    pub wood_per_tick: f64,
    pub relay_radius: i32,
    pub use_interval_ticks: u64,
    #[serde(default = "default_sprinkler_use")]
    pub sprinkler_use: f64,
}
fn default_sprinkler_use() -> f64 { 2.0 }
impl Default for PowerParams { fn default() -> Self { PowerParams {
    solar_output: 30.0, wind_output: 18.0,
    wood_generator_output: 25.0, battery_capacity: 200.0,
    terminal_use: 5.0, relay_use: 3.0, lamp_use: 1.0,
    heater_use: 3.0, robot_use: 3.0,
    wood_per_tick: 1.0 / 600.0, relay_radius: 40,
    use_interval_ticks: 300, sprinkler_use: 2.0 } } }
/// Mood sources beyond needs (RW thoughts): sleeping outdoors,
/// no dedicated bed, sleeping bag, room purpose, resource crisis.
/// All tunable (params.json "mood").
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct MoodParams {
    pub slept_outdoors: f32,
    pub slept_indoors: f32,
    pub own_bed: f32,
    pub own_sleeping_bag: f32,
    pub no_dedicated_bed: f32,
    pub shared_bed: f32,
    pub bedroom_room: f32,
    pub outdoor_activity: f32,
    pub indoor_comfort: f32,
    pub temp_discomfort: f32,
    pub water_shortage: f32,
    pub water_low: f32,
    pub food_shortage: f32,
    pub food_low: f32,
    pub resource_crisis: f32,
    pub fire_nearby: f32,
    pub sleep_thought_ticks: u64,
    pub bed_comfort: f32,
    pub sleeping_bag_comfort: f32,
    pub ground_comfort: f32,
}
impl Default for MoodParams { fn default() -> Self { MoodParams {
    slept_outdoors: -12.0, slept_indoors: 4.0, own_bed: 6.0,
    own_sleeping_bag: -3.0, no_dedicated_bed: -8.0,
    shared_bed: -5.0, bedroom_room: 4.0, outdoor_activity: 2.0,
    indoor_comfort: 3.0, temp_discomfort: -6.0,
    water_shortage: -14.0, water_low: -6.0,
    food_shortage: -14.0, food_low: -6.0, resource_crisis: -8.0,
    fire_nearby: -10.0, sleep_thought_ticks: 1800,
    bed_comfort: 1.0, sleeping_bag_comfort: 0.65,
    ground_comfort: 0.4 } } }
/// Indoor/outdoor (RW): enclosed space = indoors. Temperature is
/// buffered indoors (heater warms), work efficiency and mood
/// depend on room purpose. params.json "indoor".
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct IndoorParams {
    pub outdoor_base_temp: f32,
    pub seasonal_temp_swing: f32,
    pub day_temp_swing: f32,
    pub indoor_buffer: f32,
    pub heater_warmth: f32,
    pub comfort_min: f32,
    pub comfort_max: f32,
    pub workshop_efficiency: f32,
    pub kitchen_efficiency: f32,
    pub outdoor_work_efficiency: f32,
}
impl Default for IndoorParams { fn default() -> Self { IndoorParams {
    outdoor_base_temp: 18.0, seasonal_temp_swing: 10.0,
    day_temp_swing: 5.0, indoor_buffer: 0.55, heater_warmth: 6.0,
    comfort_min: 12.0, comfort_max: 28.0,
    workshop_efficiency: 1.15, kitchen_efficiency: 1.15,
    outdoor_work_efficiency: 0.95 } } }
/// Incidents + fault accumulation (params.json "events"): each
/// use rolls base + uses_since_maintenance * step (capped);
/// maintenance resets the counter.
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct EventParams {
    pub fire_base_prob: f32,
    pub fire_prob_per_use: f32,
    pub tank_break_base_prob: f32,
    pub tank_break_prob_per_use: f32,
    pub fault_prob_cap: f32,
    pub auto_maintain_uses: u64,
    pub fire_damage_per_tick: i32,
    pub fire_spread_prob: f32,
    pub fire_spread_interval: u64,
    pub tank_leak_interval: u64,
    pub extinguish_work: u32,
    pub repair_work: u32,
    #[serde(default = "default_story_interval")]
    pub story_interval_ticks: u64,
    #[serde(default = "default_refugee_deadline")]
    pub refugee_deadline_ticks: u64,
    #[serde(default = "default_ambush_chance")]
    pub caravan_ambush_chance: f32,
}
fn default_story_interval() -> u64 { 7200 }
fn default_refugee_deadline() -> u64 { 3600 }
fn default_ambush_chance() -> f32 { 0.35 }
impl Default for EventParams { fn default() -> Self { EventParams {
    fire_base_prob: 0.0001, fire_prob_per_use: 0.00005,
    tank_break_base_prob: 0.0001, tank_break_prob_per_use: 0.00005,
    fault_prob_cap: 0.01, auto_maintain_uses: 40,
    fire_damage_per_tick: 1, fire_spread_prob: 0.25,
    fire_spread_interval: 40, tank_leak_interval: 60,
    extinguish_work: 30, repair_work: 50, story_interval_ticks: 7200,
    refugee_deadline_ticks: 3600, caravan_ambush_chance: 0.35 } } }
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
    #[serde(default = "default_irrigation_work")]
    pub irrigation_work: u32,
    #[serde(default = "default_irrigation_cost")]
    pub irrigation_water_cost: i64,
    #[serde(default = "default_irrigation_radius")]
    pub irrigation_radius: i32,
    #[serde(default = "default_moisture_decay")]
    pub moisture_decay_per_day: f32,
    #[serde(default = "default_irrigation_bonus")]
    pub irrigation_growth_bonus: f32,
    #[serde(default = "default_dry_factor")]
    pub dry_growth_factor: f32,
    #[serde(default = "default_irrigation_reserve")]
    pub irrigation_reserve_clean_water: i64,
    #[serde(default = "default_sprinkler_radius")]
    pub sprinkler_radius: i32,
    #[serde(default = "default_sprinkler_interval")]
    pub sprinkler_interval_ticks: u64,
    #[serde(default = "default_irrigation_cost")]
    pub sprinkler_water_cost: i64,
}
fn default_sprinkler_radius() -> i32 { 3 }
fn default_sprinkler_interval() -> u64 { 300 }
fn default_irrigation_work() -> u32 { 30 }
fn default_irrigation_cost() -> i64 { 1 }
fn default_irrigation_radius() -> i32 { 2 }
fn default_moisture_decay() -> f32 { 0.55 }
fn default_irrigation_bonus() -> f32 { 0.6 }
fn default_dry_factor() -> f32 { 0.55 }
fn default_irrigation_reserve() -> i64 { 4 }
impl Default for AgricultureParams { fn default() -> Self { AgricultureParams {
    days_per_season: 15, sow_work: 30, harvest_work: 30,
    fertility_grass: 0.7, fertility_dirt: 1.0, fertility_floor: 0.0,
    fertility_road: 0.0, fertility_sand: 0.25,
    fertility_shallow_water: 0.9, fertility_deep_water: 0.0,
    irrigation_work: 30, irrigation_water_cost: 1,
    irrigation_radius: 2, moisture_decay_per_day: 0.55,
    irrigation_growth_bonus: 0.6, dry_growth_factor: 0.55,
    irrigation_reserve_clean_water: 4, sprinkler_radius: 3,
    sprinkler_interval_ticks: 300, sprinkler_water_cost: 1 } } }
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
    /// Capacity of one water tank (ONI reservoir). Colony capacity
    /// is tanks x this; overflow stays as stockpile item stacks.
    #[serde(default = "default_tank_capacity")]
    pub tank_capacity: i64,
}
fn default_tank_capacity() -> i64 { 50 }
impl Default for WaterParams { fn default() -> Self { WaterParams {
    fetch_work: 25, fetch_yield: 4, raw_water_target: 8,
    tank_capacity: 50 } } }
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
    pub commitment_breach_trust: i16, pub commitment_breach_affection: i16,
    /// Social focus switch cooldown + expiry (ticks).
    #[serde(default = "default_focus_cooldown")]
    pub focus_cooldown_ticks: u64,
    #[serde(default = "default_focus_expiry")]
    pub focus_expiry_ticks: u64,
    #[serde(default = "default_leader_bonus")]
    pub leader_work_bonus: f32,
    #[serde(default = "default_leader_radius")]
    pub leader_radius: i32,
    #[serde(default = "default_appoint_jealousy")]
    pub leader_appoint_jealousy: f32,
    #[serde(default = "default_assign_interval")]
    pub leader_assignment_interval_ticks: u64,
    #[serde(default = "default_assign_duration")]
    pub leader_assignment_duration_ticks: u64 }
fn default_assign_interval() -> u64 { 600 }
fn default_assign_duration() -> u64 { 1800 }
fn default_leader_bonus() -> f32 { 0.08 }
fn default_leader_radius() -> i32 { 12 }
fn default_appoint_jealousy() -> f32 { 6.0 }
fn default_focus_cooldown() -> u64 { 300 }
fn default_focus_expiry() -> u64 { 1200 }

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
    commitment_breach_affection: -10, focus_cooldown_ticks: 300,
    focus_expiry_ticks: 1200, leader_work_bonus: 0.08,
    leader_radius: 12, leader_appoint_jealousy: 6.0,
    leader_assignment_interval_ticks: 600,
    leader_assignment_duration_ticks: 1800 } } }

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
pub struct TechDef {
    pub id: String,
    pub name_key: String,
    #[serde(default)] pub desc_key: Option<String>,
    #[serde(default)] pub category: Option<String>,
    pub tier: u32,
    pub cost: f64,
    #[serde(default)] pub prereqs: Vec<String>,
    #[serde(default)] pub unlocks: Vec<String>,
}
pub fn tech_defs() -> Vec<TechDef> {
    serde_json::from_str(include_str!("../../mods/tech/tech.json"))
        .unwrap_or_default()
}
impl Sim {
    pub fn tech_available(&self, id: &str) -> bool {
        if self.unlocked_tech.contains(id) { return false; }
        tech_defs().iter().find(|t| t.id == id).map_or(false, |t|
            t.prereqs.iter().all(|p| self.unlocked_tech.contains(p)))
    }
    pub fn tech_missing_prereqs(&self, id: &str) -> Vec<String> {
        tech_defs().iter().find(|t| t.id == id).map(|t|
            t.prereqs.iter()
                .filter(|p| !self.unlocked_tech.contains(*p))
                .cloned().collect()).unwrap_or_default()
    }
    pub fn required_tech_for_structure(&self, structure: &str)
        -> Option<&'static str> {
        // Lamp/heater stay buildable from the start (cabin/workshop
        // prefabs contain them); basic electricity gates generators.
        match structure {
            "wind_turbine" | "wood_generator" =>
                Some("basic_electricity"),
            "battery" => Some("batteries"),
            "solar_panel" => Some("solar_power"),
            "terminal" => Some("comms_terminal"),
            "relay" => Some("relay_network"),
            _ => None,
        }
    }
    pub fn required_tech_for_recipe(&self, recipe_id: &str)
        -> Option<&'static str> {
        match recipe_id {
            "make_medicine" => Some("basic_medicine"),
            "make_advanced_medicine" => Some("advanced_medicine"),
            _ => None,
        }
    }
    pub fn choose_tech(&mut self, id: &str) -> Result<(), String> {
        let Some(t) = tech_defs().into_iter().find(|t| t.id == id)
            else { return Err(format!("unknown tech {id}")) };
        if self.unlocked_tech.contains(id) {
            return Err(format!("tech already unlocked {id}"));
        }
        let missing = self.tech_missing_prereqs(id);
        if !missing.is_empty() {
            return Err(format!("locked:{}",
                missing.join(",")));
        }
        let _ = t;
        self.current_tech = Some(id.into());
        Ok(())
    }
    fn check_tech_unlock(&mut self) {
        if let Some(id) = self.current_tech.clone() {
            if let Some(t) = tech_defs().iter().find(|t| t.id == id) {
                if self.research_points >= t.cost {
                    self.research_points -= t.cost;
                    self.unlocked_tech.insert(id.clone());
                    self.current_tech = None;
                    self.emit("tech_unlocked", None,
                        &[("tech", id)]);
                }
            }
        }
    }
    pub fn research_snapshot(&self) -> serde_json::Value {
        let defs: Vec<serde_json::Value> = tech_defs().iter()
            .map(|t| {
                let state = if self.unlocked_tech.contains(&t.id) {
                    "unlocked"
                } else if self.current_tech.as_deref()
                    == Some(t.id.as_str()) {
                    "current"
                } else if self.tech_available(&t.id) {
                    "available"
                } else { "locked" };
                serde_json::json!({
                    "id": t.id, "name_key": t.name_key,
                    "desc_key": t.desc_key,
                    "category": t.category,
                    "tier": t.tier, "cost": t.cost,
                    "prereqs": t.prereqs,
                    "missing_prereqs":
                        self.tech_missing_prereqs(&t.id),
                    "unlocks": t.unlocks,
                    "state": state,
                    "progress": if state == "current" {
                        (self.research_points / t.cost.max(1.0))
                            .clamp(0.0, 1.0)
                    } else if state == "unlocked" { 1.0 }
                      else { 0.0 },
                })
            }).collect();
        serde_json::json!({
            "points": self.research_points,
            "current": self.current_tech,
            "unlocked": self.unlocked_tech,
            "defs": defs,
        })
    }
    pub fn power_snapshot(&self) -> serde_json::Value {
        let (solar, wind, wood, batteries) = self.power_counts();
        serde_json::json!({
            "stored": self.power_stored,
            "gen": self.power_gen,
            "use": self.power_use,
            "net": self.power_gen - self.power_use,
            "cap": self.power_cap,
            "outage": self.power_outage,
            "powered": !self.power_outage,
            "solar_gen": self.power_solar,
            "wind_gen": self.power_wind,
            "wood_gen": self.power_wood,
            "solar_panels": solar,
            "wind_turbines": wind,
            "wood_generators": wood,
            "batteries": batteries,
        })
    }
    pub fn blueprint_defs_snapshot(&self) -> serde_json::Value {
        serde_json::Value::Array(BUILDABLE.iter().map(|st| {
            let required = self.required_tech_for_structure(st);
            serde_json::json!({
                "structure": st, "layer": blueprint_layer(st),
                "category": blueprint_category(st),
                "material": wall_material(st),
                "durability": wall_material(st).map(wall_durability),
                "needs": blueprint_cost(st, false),
                "work": blueprint_work(st),
                "required_tech": required,
                "unlocked": required.map_or(true, |t|
                    self.unlocked_tech.contains(t)),
            })
        }).collect())
    }
    pub fn recipe_defs_snapshot(&self) -> serde_json::Value {
        ["make_plank", "purify_water", "preserve_food",
         "repair_machine", "make_saw", "make_pot",
         "cut_stone_block", "smelt_steel", "make_medicine",
         "make_advanced_medicine",
         "make_standard_battery", "cook_meal", "make_cheese",
         "weave_cloth", "tailor_clothing",
         "make_leather_clothing", "cook_potato_meal",
         "cook_rice_meal", "make_prosthetic_arm",
         "make_prosthetic_leg", "make_neural_implant",
         "make_club", "make_bow"].iter()
            .filter_map(|id| recipe_def(id)).map(|r| {
                let required =
                    self.required_tech_for_recipe(r.id);
                serde_json::json!({
                    "id": r.id, "station": r.station,
                    "work_ticks": r.work_ticks, "tool": r.tool,
                    "consumes": r.consumes.iter().cloned()
                        .collect::<BTreeMap<_, _>>(),
                    "produces": r.produces.iter().cloned()
                        .collect::<BTreeMap<_, _>>(),
                    "required_tech": required,
                    "unlocked": required.map_or(true, |t|
                        self.unlocked_tech.contains(t)),
                })
            }).collect::<Vec<_>>().into()
    }
}
