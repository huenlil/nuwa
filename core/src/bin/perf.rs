//! Perf probe: step / snapshot / diff / serialize timings (release).
use nuwa_core::{snapshot_payload, Locale, MockL3, Sim};
use std::time::Instant;

fn fresh(seed: u64) -> Sim {
    let mut sim = Sim::new(seed);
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

fn stats(name: &str, mut v: Vec<f64>) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    let mean = v.iter().sum::<f64>() / n as f64;
    println!("{name:<28} mean {mean:8.3} ms  p50 {:8.3}  p95 {:8.3}  max {:8.3}",
        v[n / 2], v[(n * 95 / 100).min(n - 1)], v[n - 1]);
}

fn main() {
    let mut sim = fresh(42);
    // warm up to a lived-in colony (jobs, paths, stock, blueprints)
    let t = Instant::now();
    for _ in 0..3600 { sim.step(); }
    println!("warmup 3600 ticks: {:.1} ms total, tick {}", t.elapsed().as_secs_f64() * 1e3, sim.tick);

    let mut step_ms = vec![];
    for _ in 0..600 {
        let t = Instant::now();
        sim.step();
        step_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("step (1 tick)", step_ms);

    let mut snap_ms = vec![];
    let mut full = sim.snapshot();
    for _ in 0..100 {
        let t = Instant::now();
        full = sim.snapshot();
        snap_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("snapshot() build Value", snap_ms);
    let full_str = full.to_string();
    println!("full snapshot bytes: {}", full_str.len());

    let mut ser_ms = vec![];
    for _ in 0..100 {
        let t = Instant::now();
        std::hint::black_box(full.to_string());
        ser_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("full to_string", ser_ms);

    // steady-state serve cycle: step x1, snapshot, diff vs prev, serialize
    let mut prev = sim.snapshot();
    let mut cycle_ms = vec![];
    let mut diff_bytes = vec![];
    for _ in 0..200 {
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
    stats("serve cycle step+snap+diff+ser", cycle_ms);
    stats("diff bytes", diff_bytes);

    // speed 6 cycle (6 steps per 200ms slot)
    let mut prev = sim.snapshot();
    let mut c6 = vec![];
    for _ in 0..100 {
        let t = Instant::now();
        for _ in 0..6 { sim.step(); }
        let cur = sim.snapshot();
        let (payload, _) = snapshot_payload(Some(&prev), &cur);
        std::hint::black_box(payload.to_string());
        c6.push(t.elapsed().as_secs_f64() * 1e3);
        prev = cur;
    }
    stats("serve cycle speed6", c6);

    // snapshot field sizes (bytes when serialized alone)
    let full = sim.snapshot();
    let mut fields: Vec<(String, usize)> = full.as_object().unwrap().iter()
        .map(|(k, v)| (k.clone(), v.to_string().len())).collect();
    fields.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (k, n) in fields.iter().take(18) { println!("field {k:<24} {n:>8} B"); }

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
    bench!("comm_device_at(50,50)", sim.comm_device_at(50, 50));
    bench!("nearest_stockpile", sim.nearest_stockpile((50, 50)));
    bench!("tank_cells", sim.tank_cells());
    bench!("compute_mood(0)", sim.compute_mood(0));
    bench!("object_state_at x1000", { let mut a=0; for i in 0..1000 { if sim.object_state_at(i%100, i/100).is_some() {a+=1;} } a });

    // save_json (autosave hitch)
    let mut save_ms = vec![];
    for _ in 0..20 {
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
    let mut optd_bytes = vec![];
    for _ in 0..200 {
        let t = Instant::now();
        sim.step();
        let (frame, is_diff) = sync.next_frame(&sim, 1);
        let s = frame.to_json_string(Some("snapshot"), Some("snapshot_diff"));
        optd_ms.push(t.elapsed().as_secs_f64() * 1e3);
        optd_bytes.push(s.len() as f64);
        assert!(is_diff);
    }
    stats("optd cycle step+sync+ser", optd_ms);
    stats("optd diff bytes", optd_bytes);

    let mut optd6_ms = vec![];
    for _ in 0..100 {
        let t = Instant::now();
        for _ in 0..6 { sim.step(); }
        let (frame, _) = sync.next_frame(&sim, 6);
        std::hint::black_box(frame.to_json_string(Some("snapshot"), Some("snapshot_diff")));
        optd6_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("optd cycle speed6", optd6_ms);
}
