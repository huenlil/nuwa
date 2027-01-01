//! Perf probe: step / snapshot / diff / serialize timings (release).
//! Optional CLI arg: map size (default 100, e.g. `perf 250`).
use nuwa_core::{apply_option_d_diff, snapshot_payload, Locale, MockL3, Sim};
use std::time::Instant;

const CHARACTERS_JSON: &str =
    include_str!("../../../mods/characters/characters.json");

fn character_ids() -> Vec<String> {
    serde_json::from_str::<Vec<serde_json::Value>>(CHARACTERS_JSON)
        .unwrap().iter()
        .filter_map(|d| d["id"].as_str().map(|x| x.to_string()))
        .collect()
}

/// characters: None = default opening 3; Some(ids) = selection
/// (the plain perf benchmark passes all ids to keep its
/// historical 8-pawn baseline).
fn fresh(seed: u64, sz: i32, characters: Option<&[String]>)
    -> Result<Sim, String> {
    let mut sim = Sim::new_with_size(seed, sz, sz);
    sim.locale = Locale::new("zh-Hant");
    let _ = sim.locale.load(include_str!("../../locales/zh-Hant.json"));
    let _ = sim.locale.load(include_str!("../../../mods/characters/locales/zh-Hant.json"));
    let _ = sim.locale.load(include_str!("../../../mods/tutorial/locales/zh-Hant.json"));
    let _ = sim.locale.load_fallback(include_str!("../../locales/en.json"));
    sim.load_mod_actions(include_str!("../../../mods/survival-workshop/actions.json")).unwrap();
    sim.load_characters_selected(CHARACTERS_JSON, characters)?;
    for i in 0..sim.pawns.len() as u32 {
        let _ = sim.apply_l3_direction(i, &MockL3);
    }
    Ok(sim)
}

fn stats_unit(name: &str, mut v: Vec<f64>, unit: &str) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    let mean = v.iter().sum::<f64>() / n as f64;
    println!("{name:<28} mean {mean:8.3} {unit:<2}  p50 {:8.3}  p95 {:8.3}  max {:8.3}",
        v[n / 2], v[(n * 95 / 100).min(n - 1)], v[n - 1]);
}

fn stats(name: &str, v: Vec<f64>) {
    stats_unit(name, v, "ms");
}

fn elem_key(field: &str, e: &serde_json::Value) -> String {
    match field {
        "objects" | "zones" | "crops" => format!("{},{}", e["x"].as_i64().unwrap_or(0), e["y"].as_i64().unwrap_or(0)),
        "resources" => format!("{},{},{}", e["kind"].as_str().unwrap_or(""), e["x"], e["y"]),
        _ => e["id"].to_string(),
    }
}

fn normalize_keyed(mut v: serde_json::Value) -> serde_json::Value {
    if let Some(obj) = v.as_object_mut() {
        for k in ["objects", "zones", "resources", "crops",
                  "pawns", "items", "blueprints", "animals",
                  "hostiles", "bills", "incidents",
                  "expeditions", "missions"] {
            if let Some(arr) = obj.get_mut(k).and_then(|x| x.as_array_mut()) {
                arr.sort_by_key(|e| elem_key(k, e));
            }
        }
    }
    v
}


/// Autonomous-survival probe (Hu 2026-12-31): no player input,
/// N days. Usage: `perf survival <seed> [days] [pop]`, where
/// pop is a headcount (first pop pool characters; omitted =
/// default opening 3, pass 8 for the old full-roster probe) or
/// a comma-separated id list (e.g. elena_voss,awa,old_mao).
/// Prints per-need minima, ticks spent below crisis thresholds,
/// deaths/downed, and daily food/clean-water stock.
fn survival(seed: u64, days: u64, pop: Option<&str>) {
    let selection: Option<Vec<String>> = match pop {
        None => None,
        Some(arg) => match arg.parse::<usize>() {
            Ok(n) => {
                let ids = character_ids();
                if n == 0 || n > 32 {
                    eprintln!("pop must be 1..=32 or comma-separated character ids");
                    std::process::exit(2);
                }
                // pop > pool: load full pool, clone pawns after fresh()
                Some(ids[..n.min(ids.len())].to_vec())
            }
            Err(_) => Some(arg.split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty()).collect()),
        },
    };
    let mut sim = match fresh(seed, 250, selection.as_deref()) {
        Ok(sim) => sim,
        Err(e) => {
            eprintln!("survival: {e}");
            std::process::exit(2);
        }
    };
    // pop beyond the 8-character pool: clone pawns (new ids, offset
    // positions) for scale measurement only.
    if let Some(n) = pop.and_then(|a| a.parse::<usize>().ok()) {
        let base = sim.pawns.len();
        let mut next_id = sim.pawns.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let mut k = 0usize;
        while sim.pawns.len() < n {
            let mut c = sim.pawns[k % base].clone();
            c.id = next_id; next_id += 1;
            c.x += (k as i32 % 5) - 2; c.y += (k as i32 / 5) - 1;
            c.job = None; c.job_queue.clear();
            sim.pawns.push(c);
            k += 1;
        }
    }
    let tpd = sim.params.daynight.ticks_per_day.max(1);
    let total = tpd * days;
    let names = ["hunger","sleep","belonging","entertainment","hygiene","safety","mood"];
    let mut mins = [f32::MAX; 7];
    let mut crisis = [0u64; 7]; // ticks any pawn < 10 (mood < 25)
    let mut downed_ticks = 0u64;
    let mut zero_food = 0u64; let mut zero_water = 0u64;
    let mut daily = Vec::new();
    let mut job_ticks: std::collections::BTreeMap<String,u64> = Default::default();
    for t in 0..total {
        sim.step();
        let stock = sim.stock_map();
        let food: i64 = ["food","preserved_food","meal","egg","milk","meat","cheese","potato","rice"]
            .iter().map(|k| stock.get(*k).copied().unwrap_or(0)).sum();
        let water = stock.get("clean_water").copied().unwrap_or(0);
        if food == 0 { zero_food += 1; }
        if water == 0 { zero_water += 1; }
        let mut any_crisis = [false; 7];
        for p in &sim.pawns {
            *job_ticks.entry(p.job.as_ref().map(|j| j.action_id.clone()).unwrap_or_else(|| "(none)".into())).or_insert(0) += 1;
            if !p.alive { continue; }
            let v = [p.hunger,p.sleep,p.belonging,p.entertainment,p.hygiene,p.safety,p.mood];
            for i in 0..7 {
                mins[i] = mins[i].min(v[i]);
                let th = if i == 6 { 25.0 } else { 10.0 };
                if v[i] < th { any_crisis[i] = true; }
            }
            if sim.pawn_downed(p) { downed_ticks += 1; }
        }
        for i in 0..7 { if any_crisis[i] { crisis[i] += 1; } }
        if (t + 1) % tpd == 0 {
            let alive = sim.pawns.iter().filter(|p| p.alive).count();
            daily.push(format!("day{} alive={} food={} clean_water={} raw={} wood={}",
                (t + 1) / tpd, alive, food, water,
                stock.get("raw_water").copied().unwrap_or(0),
                stock.get("wood").copied().unwrap_or(0)));
        }
    }
    let alive = sim.pawns.iter().filter(|p| p.alive).count();
    println!("SURVIVAL seed={seed} days={days} ticks={total} alive={alive}/{} downed_pawn_ticks={downed_ticks} zero_food_ticks={zero_food} zero_water_ticks={zero_water}",
        sim.pawns.len());
    for i in 0..7 {
        println!("  {:<14} min={:6.1} crisis_ticks={}", names[i], mins[i], crisis[i]);
    }
    for d in daily { println!("  {d}"); }
    println!("  jobs: {:?}", job_ticks);
    for p in &sim.pawns {
        println!("  pawn{} {} alive={} hunger={:.0} sleep={:.0} mood={:.0} job={:?} death={:?}",
            p.id, p.name, p.alive, p.hunger, p.sleep, p.mood,
            p.job.as_ref().map(|j| j.action_id.clone()), p.death_cause);
    }
    let ok = alive == sim.pawns.len() && downed_ticks == 0
        && zero_food < tpd / 2 && zero_water < tpd / 2
        && crisis.iter().all(|&c| c < tpd);
    println!("SURVIVAL_RESULT seed={seed} {}", if ok { "PASS" } else { "FAIL" });
    if !ok { std::process::exit(1); }
}

/// Schedule audit probe (Hu 2026-12-31: 作息系統真的正常嗎):
/// `perf schedule <seed> [days]` — default opening 3, no player
/// input. Per pawn: sleep episodes (start hour, continuous
/// ticks/hours, needs at wake), and job-category ticks inside
/// each schedule block (sleep/work/recreation/anything), so
/// schedule violations (work in sleep block etc.) are visible.
fn schedule_audit(seed: u64, days: u64) {
    let mut sim = fresh(seed, 100, None).unwrap();
    let tpd = sim.params.daynight.ticks_per_day.max(1);
    let total = tpd * days;
    let n = sim.pawns.len();
    // category: sleep | work | leisure | survival | idle
    let cat = |a: Option<&str>| -> &'static str {
        match a {
            None => "idle",
            Some("core:sleep") => "sleep",
            Some("core:relax") | Some("core:socialize") => "leisure",
            Some("core:eat") | Some("core:drink_water")
            | Some("core:drink_raw") | Some("core:wash")
            | Some("core:wash_river") | Some("core:charge") => "survival",
            Some(_) => "work",
        }
    };
    // block -> cat -> ticks, per pawn
    let mut dist: Vec<std::collections::BTreeMap<(String, &'static str), u64>> =
        vec![Default::default(); n];
    let mut episodes: Vec<Vec<String>> = vec![vec![]; n];
    // T-CORE-13: per-pawn work-block action ticks + research
    // share, so idle concentration / bench monopoly is visible
    let mut work_actions: Vec<std::collections::BTreeMap<String, u64>> =
        vec![Default::default(); n];
    let mut research_ticks: Vec<u64> = vec![0; n];
    let mut sleep_start: Vec<Option<u64>> = vec![None; n];
    let mut prev_sleep: Vec<bool> = vec![false; n];
    for _ in 0..total {
        sim.step();
        for i in 0..n {
            let p = &sim.pawns[i];
            if !p.alive { continue; }
            let block = sim.current_schedule(p).to_string();
            let c = cat(p.job.as_ref().map(|j| j.action_id.as_str()));
            if block == "work" {
                *work_actions[i].entry(p.job.as_ref()
                    .map(|j| j.action_id.clone())
                    .unwrap_or_else(|| "(idle)".into()))
                    .or_insert(0) += 1;
            }
            if p.job.as_ref().map_or(false,
                |j| j.action_id == "core:research") {
                research_ticks[i] += 1;
            }
            *dist[i].entry((block, c)).or_insert(0) += 1;
            let sleeping = c == "sleep";
            if sleeping && !prev_sleep[i] {
                sleep_start[i] = Some(sim.tick);
            }
            if !sleeping && prev_sleep[i] {
                if let Some(s) = sleep_start[i].take() {
                    let dur = sim.tick - s;
                    episodes[i].push(format!(
                        "day{} {:02}:{:02} dur={}t/{:.1}h wake_sleep={:.0} hunger={:.0} safety={:.0} next={:?} block={}",
                        s / tpd + 1, (s % tpd) * 24 / tpd,
                        ((s % tpd) * 24 * 60 / tpd) % 60,
                        dur, dur as f64 / (tpd as f64 / 24.0),
                        p.sleep, p.hunger, p.safety,
                        p.job.as_ref().map(|j| j.action_id.clone()),
                        sim.current_schedule(p)));
                }
            }
            prev_sleep[i] = sleeping;
        }
    }
    println!("SCHEDULE seed={seed} days={days} pawns={n}");
    for i in 0..n {
        let p = &sim.pawns[i];
        println!("pawn{} {} sched={:?}", p.id, p.name, p.schedule);
        for e in &episodes[i] { println!("  sleep {e}"); }
        if let Some(s) = sleep_start[i] {
            println!("  sleep day{} {:02}:00 still asleep at end dur={}t",
                s / tpd + 1, (s % tpd) * 24 / tpd, sim.tick - s);
        }
        for ((block, c), t) in &dist[i] {
            println!("  {block:<10} {c:<9} {t:>6}t {:5.1}h",
                *t as f64 / (tpd as f64 / 24.0));
        }
        let work_total: u64 = work_actions[i].values().sum();
        let idle = work_actions[i].get("(idle)").copied().unwrap_or(0);
        println!("  work idle {:.1}% ({idle}/{work_total}t) actions={:?}",
            if work_total > 0 {
                idle as f64 * 100.0 / work_total as f64
            } else { 0.0 },
            work_actions[i]);
    }
    let research_total: u64 = research_ticks.iter().sum();
    for i in 0..n {
        let p = &sim.pawns[i];
        println!("research pawn{} {} skill={} prio={} {}t share={:.1}%",
            p.id, p.name, p.skill_level("research"),
            p.work_priority("research"), research_ticks[i],
            if research_total > 0 {
                research_ticks[i] as f64 * 100.0
                    / research_total as f64
            } else { 0.0 });
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("schedule") {
        let seed: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(42);
        let days: u64 = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(3);
        schedule_audit(seed, days);
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("survival") {
        let seed: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(42);
        let days: u64 = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(7);
        let pop = std::env::args().nth(4);
        survival(seed, days, pop.as_deref());
        return;
    }
    let map_sz: i32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(250);
    let all_ids = character_ids();
    let mut sim = fresh(42, map_sz, Some(&all_ids)).unwrap();
    let obj_init = sim.object_state.len();
    println!("init map {}x{} ({} cells), static objects {}, resources {}, pawns {}, animals {}",
        sim.w, sim.h, sim.w * sim.h, obj_init, sim.resources.len(), sim.pawns.len(), sim.animals.len());

    // warm up to a lived-in colony (jobs, paths, stock, blueprints)
    let t = Instant::now();
    for _ in 0..3600 { sim.step(); }
    println!("warmup 3600 ticks: {:.1} ms total, tick {}", t.elapsed().as_secs_f64() * 1e3, sim.tick);
    println!("post-warmup: objects {}, resources {}, pawns {}, animals {}",
        sim.object_state.len(), sim.resources.len(), sim.pawns.len(), sim.animals.len());

    let mut step_ms = vec![];
    for _ in 0..600 {
        let t = Instant::now();
        sim.step();
        step_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("step (1 tick)", step_ms);

    let legacy_iters = if map_sz <= 100 { 100 } else { 20 };
    let mut snap_ms = vec![];
    let mut full = sim.snapshot();
    for _ in 0..legacy_iters {
        let t = Instant::now();
        full = sim.snapshot();
        snap_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("snapshot() build Value", snap_ms);
    let full_str = full.to_string();
    println!("full snapshot bytes: {}", full_str.len());

    let mut ser_ms = vec![];
    for _ in 0..legacy_iters {
        let t = Instant::now();
        std::hint::black_box(full.to_string());
        ser_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("full to_string", ser_ms);

    // steady-state legacy serve cycle: step x1, snapshot, diff vs prev, serialize
    let legacy_cycle_iters = if map_sz <= 100 { 200 } else { 25 };
    let mut prev = sim.snapshot();
    let mut cycle_ms = vec![];
    let mut diff_bytes = vec![];
    for _ in 0..legacy_cycle_iters {
        let t = Instant::now();
        sim.step();
        let cur = sim.snapshot();
        let (payload, is_diff) = snapshot_payload(Some(&prev), &cur);
        let s = payload.to_string();
        cycle_ms.push(t.elapsed().as_secs_f64() * 1e3);
        diff_bytes.push(s.len() as f64);
        assert!(is_diff);
        prev = cur;
    }
    stats("legacy cycle step+snap+diff", cycle_ms);
    stats_unit("legacy diff bytes", diff_bytes, "B");

    // snapshot field sizes (bytes when serialized alone)
    let full = sim.snapshot();
    let mut fields: Vec<(String, usize)> = full.as_object().unwrap().iter()
        .map(|(k, v)| (k.clone(), v.to_string().len())).collect();
    fields.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (k, n) in fields.iter().take(12) { println!("field {k:<24} {n:>8} B"); }

    let (cx, cy) = (sim.w / 2, sim.h / 2);
    let map_w = sim.w;
    // public sub-call timings x200
    macro_rules! bench { ($name:expr, $e:expr) => {{
        let mut v = vec![];
        for _ in 0..200 { let t = Instant::now(); std::hint::black_box($e); v.push(t.elapsed().as_secs_f64()*1e3); }
        stats($name, v);
    }}}
    bench!("power_networks", sim.power_networks());
    bench!("material_alerts", sim.material_alerts());
    bench!("expeditions_snapshot", sim.expeditions_snapshot());
    bench!("leader_snapshot", sim.leader_snapshot());
    bench!("factions_snapshot", sim.factions_snapshot());
    bench!("research_snapshot", sim.research_snapshot());
    bench!("blueprint_defs_snapshot", sim.blueprint_defs_snapshot());
    bench!("recipe_defs_snapshot", sim.recipe_defs_snapshot());
    bench!("stock_map", sim.stock_map());
    bench!("rooms", sim.rooms());
    bench!("comm_device_at(camp)", sim.comm_device_at(cx, cy));
    bench!("nearest_stockpile", sim.nearest_stockpile((cx, cy)));
    bench!("tank_cells", sim.tank_cells());
    bench!("compute_mood(0)", sim.compute_mood(0));
    bench!("object_state_at x1000", { let mut a=0; for i in 0..1000 { if sim.object_state_at(i%map_w, i/map_w).is_some() {a+=1;} } a });

    // save_json (autosave hitch)
    let mut save_ms = vec![];
    for _ in 0..10 {
        let t = Instant::now();
        std::hint::black_box(sim.save_json());
        save_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("save_json", save_ms);

    // Option D SyncSession benchmark (exact serve.rs wire path: typed OptionDDiff)
    let mut sync = nuwa_core::SyncSession::new().with_resync_interval(0);
    let (full_frame, _) = sync.next_frame(&sim, 1);
    println!("snapshot_v2 full bytes: {}", full_frame.to_json_string(Some("snapshot"), Some("snapshot_diff")).len());
    let mut optd_ms = vec![];
    let mut optd_sync_ms = vec![];
    let mut optd_bytes = vec![];
    for _ in 0..200 {
        let t0 = Instant::now();
        sim.step();
        let t1 = Instant::now();
        let (frame, is_diff) = sync.next_frame(&sim, 1);
        let s = frame.to_json_string(Some("snapshot"), Some("snapshot_diff"));
        let t2 = Instant::now();
        optd_ms.push((t2 - t0).as_secs_f64() * 1e3);
        optd_sync_ms.push((t2 - t1).as_secs_f64() * 1e3);
        optd_bytes.push(s.len() as f64);
        assert!(is_diff);
    }
    stats("optd cycle step+sync+ser", optd_ms);
    stats("optd sync+ser only", optd_sync_ms);
    stats_unit("optd diff bytes", optd_bytes, "B");

    let mut optd6_ms = vec![];
    for _ in 0..100 {
        let t = Instant::now();
        for _ in 0..6 { sim.step(); }
        let (frame, _) = sync.next_frame(&sim, 6);
        std::hint::black_box(frame.to_json_string(Some("snapshot"), Some("snapshot_diff")));
        optd6_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("optd cycle speed6", optd6_ms);

    // Option D 2000-tick zero-drift verification (dirty-merge == full)
    let verify_ticks = 2000;
    let mut vsync = nuwa_core::SyncSession::new().with_resync_interval(0);
    let (mut state, is_diff0) = vsync.next_payload(&sim, 1);
    assert!(!is_diff0);
    let mut mismatches = 0usize;
    let t_v = Instant::now();
    for step_i in 0..verify_ticks {
        let sp = if step_i % 5 == 0 { 6 } else { 1 };
        sim.step();
        let (diff, is_diff) = vsync.next_payload(&sim, sp);
        if is_diff {
            state = apply_option_d_diff(&state, &diff);
        } else {
            state = diff;
        }
        // check every 50 ticks plus last tick so 2000 ticks completes quickly
        if step_i % 50 == 49 || step_i + 1 == verify_ticks {
            let mut full = sim.snapshot_v2();
            full["speed"] = serde_json::json!(sp);
            let a = normalize_keyed(state.clone());
            let b = normalize_keyed(full);
            if a != b {
                mismatches += 1;
                if mismatches <= 3 {
                    let ao = a.as_object().unwrap();
                    let bo = b.as_object().unwrap();
                    for k in bo.keys() {
                        if ao.get(k) != bo.get(k) {
                            println!("MISMATCH step {step_i} field '{k}'");
                        }
                    }
                    for k in ao.keys() {
                        if !bo.contains_key(k) {
                            println!("EXTRA step {step_i} field '{k}'");
                        }
                    }
                }
            }
        }
    }
    println!("optd verify {verify_ticks} ticks: {mismatches} mismatches ({:.1} ms)",
        t_v.elapsed().as_secs_f64() * 1e3);
}
