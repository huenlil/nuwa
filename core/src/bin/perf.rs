//! Perf probe: step / snapshot / diff / serialize timings (release).
//! Optional CLI arg: map size (default 100, e.g. `perf 250`).
use nuwa_core::{apply_option_d_diff, snapshot_payload, Locale, MockL3, Sim};
use std::time::Instant;

fn fresh(seed: u64, sz: i32) -> Sim {
    let mut sim = Sim::new_with_size(seed, sz, sz);
    sim.locale = Locale::new("zh-Hant");
    let _ = sim.locale.load(include_str!("../../locales/zh-Hant.json"));
    let _ = sim.locale.load(include_str!("../../../mods/characters/locales/zh-Hant.json"));
    let _ = sim.locale.load(include_str!("../../../mods/tutorial/locales/zh-Hant.json"));
    let _ = sim.locale.load_fallback(include_str!("../../locales/en.json"));
    sim.load_mod_actions(include_str!("../../../mods/survival-workshop/actions.json")).unwrap();
    sim.load_characters(include_str!("../../../mods/characters/characters.json")).unwrap();
    for i in 0..8 { let _ = sim.apply_l3_direction(i, &MockL3); }
    sim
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

fn main() {
    let map_sz: i32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(100);
    let mut sim = fresh(42, map_sz);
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
