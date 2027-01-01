//! Live core server: JSON-lines over TCP (spec 04A batched snapshot + commands).
//! Client -> core:
//!   {"type":"intent","pawn_id":0,"action_id":"core:chop","params":{}}
//!   {"type":"speed","value":3}   (0=pause,1,3,6)
//!   {"type":"clear_direction","pawn_id":0}
//!   {"type":"ai_config","config":{...}}
//!   {"type":"ai_manual","pawn_id":0|null}
//!   {"type":"ai_test","config":{...}}
//!   {"type":"blueprint","structure":"wall","x":50,"y":50} | {"type":"blueprint","prefab":"cabin2","x":50,"y":50,"rotation":0}
//!   {"type":"work","pawn_id":0,"group":"construction","priority":1}
//!   {"type":"tech","id":"comms_terminal"}
//!   {"type":"cancel_blueprint","id":0 | "group_id":0 | "x":50,"y":50}
//!   {"type":"goto","pawn_id":0,"x":50,"y":50}
//!   {"type":"draft","pawn_id":0,"drafted":true}
//!   {"type":"medical_policy","pawn_id":0,"policy":"herbal"}
//!   {"type":"cancel_job","pawn_id":0}
//!   {"type":"delete_zone","x":50,"y":50}
//!   {"type":"erase","x":50,"y":50,"x2":52,"y2":52}
//!   {"type":"designate"|"cancel_designation"|"prioritize",...}
//!   {"type":"bill",...}
//!   {"type":"save","op":"list|save|load|delete|settings|export|import","slot":"slot1"}
//!   {"type":"new_game","seed":42,"characters":["elena_voss","awa","old_mao"]}
//!     (characters omitted = default opening 3; unknown id = cmd_reply ok:false, colony kept)
//!   {"type":"combat","op":"equip|unequip|attack|stop_attack",...}
//!   {"type":"seed","op":"export|import|validate","code":"NUWA1-42-...."}
//!   {"type":"tutorial","op":"skip|reset|status"}
//! Core -> client:
//!   {"type":"snapshot", ...} first / on reset, then
//!   {"type":"snapshot_diff", ...} field-level diffs every ~200ms
//!   {"type":"ai_reply","op":"config|manual|test","ok":true|false,...}
//!   {"type":"cmd_reply","cmd":"...","ok":true|false,"error":...}
//!   {"type":"save_reply","op":"...","ok":true|false,"result":...,"error":...}
use nuwa_core::{character_selection_from_json, map_options_from_json, AiConfig, Intent, Locale, MockL3, OpenAiCompatibleProvider, Sim};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};

fn send_line(writer: &Arc<Mutex<TcpStream>>, line: &str) -> bool {
    let Ok(mut w) = writer.lock() else { return false };
    writeln!(w, "{line}").is_ok()
}

fn notify_gen(tick_gen: &(Mutex<u64>, Condvar)) {
    let (lock, cvar) = tick_gen;
    *lock.lock().unwrap() += 1;
    cvar.notify_all();
}

fn reply_cmd(writer: &Arc<Mutex<TcpStream>>, cmd: &str, r: Result<(), String>) {
    let msg = match r {
        Ok(()) => serde_json::json!({"type": "cmd_reply", "cmd": cmd, "ok": true}),
        Err(e) => serde_json::json!({"type": "cmd_reply", "cmd": cmd, "ok": false, "error": e}),
    };
    let _ = send_line(writer, &msg.to_string());
}

fn normalize_ai_config(mut v: serde_json::Value) -> serde_json::Value {
    if let Some(obj) = v.as_object_mut() {
        if let Some(tm) = obj.get("timeout_ms") {
            if !tm.is_u64() {
                if let Some(f) = tm.as_f64() {
                    let clamped = f.round().clamp(1_000.0, 120_000.0) as u64;
                    obj.insert("timeout_ms".into(), serde_json::json!(clamped));
                }
            }
        }
    }
    v
}

// ---------- save slots (same host format as web.rs: core/saves) ----------
// Godot and web share <core>/saves/<slot>.json wrappers
// {meta:{slot,day,population,saved_at,mode,...}, data:"<save json>"}.
fn save_dir() -> std::path::PathBuf {
    if let Ok(d) = std::env::var("NUWA_SAVE_DIR") {
        return std::path::PathBuf::from(d);
    }
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if manifest.exists() { manifest.join("saves") }
    else { std::path::PathBuf::from("saves") }
}
fn valid_slot(slot: &str) -> bool {
    !slot.is_empty() && slot.len() <= 40
        && slot.chars().all(|c| c.is_ascii_alphanumeric()
                             || c == '_' || c == '-')
}
fn slot_path(slot: &str) -> std::path::PathBuf {
    save_dir().join(format!("{slot}.json"))
}
fn prepare_slot(sim: &Sim, slot: &str)
    -> Result<(serde_json::Value, String), String> {
    if !valid_slot(slot) { return Err("invalid slot name".into()); }
    if sim.save_settings.mode == "ironman" && slot != "ironman" {
        return Err("ironman mode: only the ironman slot".into());
    }
    let mut meta = sim.save_meta();
    meta["slot"] = serde_json::json!(slot);
    meta["saved_at"] = serde_json::json!(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs()).unwrap_or(0));
    let wrapper = serde_json::json!({"meta": meta.clone(),
        "data": sim.save_json()});
    Ok((meta, wrapper.to_string()))
}
fn write_prepared(slot: &str, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(save_dir()).map_err(|e| e.to_string())?;
    let tmp = save_dir().join(format!(".{slot}.tmp"));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, slot_path(slot)).map_err(|e| e.to_string())?;
    Ok(())
}
fn write_slot(sim: &Sim, slot: &str) -> Result<serde_json::Value, String> {
    let (meta, text) = prepare_slot(sim, slot)?;
    write_prepared(slot, &text)?;
    Ok(meta)
}
fn list_slots() -> Vec<serde_json::Value> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(save_dir()) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(slot) = name.strip_suffix(".json") else { continue };
            if !valid_slot(slot) || slot == "settings" { continue; }
            if let Ok(text) = std::fs::read_to_string(e.path()) {
                if let Ok(w) = serde_json::from_str::<serde_json::Value>(&text) {
                    let mut meta = w["meta"].clone();
                    if meta.is_null() { meta = serde_json::json!({}); }
                    meta["slot"] = serde_json::json!(slot);
                    out.push(meta);
                }
            }
        }
    }
    out.sort_by(|a, b| a["slot"].as_str().cmp(&b["slot"].as_str()));
    out
}
fn latest_slot(mode: &str) -> Option<String> {
    if mode == "ironman" {
        return slot_path("ironman").exists()
            .then(|| "ironman".to_string());
    }
    list_slots().into_iter().max_by_key(|m| (
        m["saved_at"].as_u64().unwrap_or(0),
        m["tick"].as_u64().unwrap_or(0)))
        .and_then(|m| m["slot"].as_str().map(|x| x.to_string()))
}
fn apply_sim_locale(sim: &mut Sim, lang: &str) {
    let is_en = lang.starts_with("en");
    let tag = if is_en { "en" } else { "zh-Hant" };
    sim.locale = Locale::new(tag);
    if is_en {
        let _ = sim.locale.load(include_str!("../../locales/en.json"));
        let _ = sim.locale.load(include_str!("../../../mods/characters/locales/en.json"));
        let _ = sim.locale.load(include_str!("../../../mods/tutorial/locales/en.json"));
    } else {
        let _ = sim.locale.load(include_str!("../../locales/zh-Hant.json"));
        let _ = sim.locale.load(include_str!("../../../mods/characters/locales/zh-Hant.json"));
        let _ = sim.locale.load(include_str!("../../../mods/tutorial/locales/zh-Hant.json"));
    }
    let _ = sim.locale.load_fallback(include_str!("../../locales/en.json"));
}

/// characters: None = default opening 3; Some(ids) = selection.
/// Err leaves the caller's running sim untouched.
fn fresh_sim(seed: u64, keep: Option<&Sim>,
             characters: Option<&[String]>) -> Result<Sim, String> {
    fresh_sim_map(seed, keep, characters, 250, "plains")
}
fn fresh_sim_map(seed: u64, keep: Option<&Sim>,
             characters: Option<&[String]>, map_size: i32,
             map_type: &str) -> Result<Sim, String> {
    let mut sim = Sim::new_with_options(seed, map_size, map_type);
    apply_sim_locale(&mut sim, keep.map(|s| s.locale.lang.as_str()).unwrap_or("zh-Hant"));
    sim.load_mod_actions(include_str!("../../../mods/survival-workshop/actions.json")).unwrap();
    sim.load_characters_selected(
        include_str!("../../../mods/characters/characters.json"),
        characters)?;
    for i in 0..sim.pawns.len() as u32 {
        let _ = sim.apply_l3_direction(i, &MockL3);
    }
    if let Some(old) = keep {
        sim.ai_config = old.ai_config.clone();
        sim.save_settings = old.save_settings.clone();
    }
    Ok(sim)
}

fn main() {
    let port: u16 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(17777);
    let mut sim = fresh_sim(42, None, None).unwrap();
    if let Ok(model) = std::env::var("NUWA_AI_MODEL") {
        let cfg = AiConfig {
            enabled: true,
            endpoint: std::env::var("NUWA_AI_ENDPOINT")
                .unwrap_or_else(|_| "http://localhost:11434/v1".into()),
            model,
            api_key: std::env::var("NUWA_AI_API_KEY").unwrap_or_default(),
            timeout_ms: std::env::var("NUWA_AI_TIMEOUT_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(30_000),
            temperature: 0.7,
        };
        match sim.set_ai_config(cfg) {
            Ok(()) => println!("AI enabled: {} {}", sim.ai_config.endpoint, sim.ai_config.model),
            Err(e) => println!("AI config error: {e}"),
        }
    }

    if let Ok(text) = std::fs::read_to_string(save_dir().join("settings.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            let _ = sim.apply_save_cmd(&serde_json::json!(
                {"op": "settings", "mode": v["mode"],
                 "autosave": v["autosave"]}));
        }
    }
    if std::env::var("NUWA_NO_AUTOLOAD").is_err() {
        if let Some(slot) = latest_slot(&sim.save_settings.mode) {
            if let Ok(text) = std::fs::read_to_string(slot_path(&slot)) {
                let prev_ai = sim.ai_config.clone();
                match sim.apply_save_cmd(&serde_json::json!(
                    {"op": "import", "data": text})) {
                    Ok(_) => {
                        if prev_ai.enabled || !prev_ai.model.is_empty() {
                            sim.ai_config = prev_ai;
                        } else if sim.ai_config.api_key.is_empty() {
                            sim.ai_config.api_key = prev_ai.api_key;
                        }
                        println!("autoloaded save slot {slot} tick {}",
                                 sim.tick);
                    }
                    Err(e) => println!(
                        "autoload slot {slot} failed: {e} (fresh start)"),
                }
            }
        }
    }
    println!("save dir: {}", save_dir().display());
    let sim = Arc::new(Mutex::new(sim));
    // Snapshot generation: writers wait on this instead of polling
    // on their own unsynchronized 200ms sleep (the two independent
    // sleeps beat against each other: duplicate ticks, skipped
    // ticks, 0-200ms extra latency jitter = perceived stutter).
    let tick_gen = Arc::new((Mutex::new(0u64), Condvar::new()));
    // L3 worker: perform HTTP calls one at a time WITHOUT holding the sim lock.
    {
        let sim = sim.clone();
        let tick_gen_ai = tick_gen.clone();
        std::thread::spawn(move || loop {
            let taken = { sim.lock().unwrap().take_ai_requests(1) };
            if taken.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(250));
                continue;
            }
            for payload in taken {
                let cfg = { sim.lock().unwrap().ai_config.clone() };
                let result = if cfg.enabled {
                    OpenAiCompatibleProvider::new(cfg.clone()).chat(&payload.messages)
                } else {
                    Err("AI disabled; mock direction".to_string())
                };
                {
                    let mut g = sim.lock().unwrap();
                    match &result {
                        Ok(content) => {
                            let _ = g.apply_ai_result(payload.request_id, Ok(content), &cfg.model);
                        }
                        Err(e) => {
                            let _ = g.apply_ai_result(payload.request_id, Err(e), &cfg.model);
                        }
                    }
                }
                notify_gen(&tick_gen_ai);
            }
        });
    }

    let speed = Arc::new(Mutex::new(1u32));
    // Single shared simulation loop (prevents double-stepping across reconnects/clients).
    {
        let sim = sim.clone();
        let speed = speed.clone();
        let tick_gen = tick_gen.clone();
        std::thread::spawn(move || {
            let mut last_periodic = std::time::Instant::now();
            let mut last_periodic_tick = 0u64;
            // Deadline scheduling: fixed 200ms cadence regardless
            // of step cost (sleep-after-work drifts by step time).
            let period = std::time::Duration::from_millis(200);
            let mut deadline = std::time::Instant::now() + period;
            loop {
            let sp = *speed.lock().unwrap();
            if sp > 0 {
                let prepared = {
                    let mut g = sim.lock().unwrap();
                    for _ in 0..sp {
                        g.step();
                    }
                    let periodic = g.save_settings.autosave != "off"
                        && g.tick != last_periodic_tick
                        && last_periodic.elapsed()
                            >= std::time::Duration::from_secs(60);
                    if g.take_autosave_due() || periodic {
                        last_periodic = std::time::Instant::now();
                        last_periodic_tick = g.tick;
                        let slot = if g.save_settings.mode == "ironman" {
                            "ironman" } else { "autosave" };
                        // serialize under lock, write file outside
                        Some((slot.to_string(), g.tick,
                              prepare_slot(&g, slot)))
                    } else { None }
                };
                notify_gen(&tick_gen);
                if let Some((slot, tick, prep)) = prepared {
                    match prep.and_then(|(_, text)|
                        write_prepared(&slot, &text)) {
                        Ok(_) => println!("autosaved slot {slot} tick {tick}"),
                        Err(e) => println!("autosave failed: {e}"),
                    }
                }
            }
            let now = std::time::Instant::now();
            if deadline <= now {
                // fell behind (slow step / autosave): resync, do
                // not spiral through catch-up bursts
                deadline = now + period;
            } else {
                std::thread::sleep(deadline - now);
                deadline += period;
            }
            }
        });
    }

    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    println!("nuwa-core serving on 127.0.0.1:{port}");
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let sim = sim.clone();
        let speed = speed.clone();
        let tick_gen_w = tick_gen.clone();
        std::thread::spawn(move || {
            let reader_stream = match stream.try_clone() {
                Ok(s) => s,
                Err(_) => return,
            };
            let writer = Arc::new(Mutex::new(stream));
            let reader = BufReader::new(reader_stream);

            // reader thread: commands
            let sim_r = sim.clone();
            let speed_r = speed.clone();
            let writer_r = writer.clone();
            let tick_gen_r = tick_gen_w.clone();
            std::thread::spawn(move || {
                for line in reader.lines() {
                    let Ok(line) = line else { break };
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                    let msg_type = v["type"].as_str().unwrap_or("");
                    match msg_type {
                        "intent" => {
                            let intent = Intent {
                                pawn_id: v["pawn_id"].as_u64().unwrap_or(0) as u32,
                                action_id: v["action_id"].as_str().unwrap_or("").into(),
                                params: if v["params"].is_null() {
                                    serde_json::json!({})
                                } else {
                                    v["params"].clone()
                                },
                                source: "player".into(),
                            };
                            let r = sim_r.lock().unwrap().submit_intent(intent);
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "intent", r);
                        }
                        "speed" => {
                            *speed_r.lock().unwrap() = v["value"].as_u64().unwrap_or(1) as u32;
                            notify_gen(&tick_gen_r);
                        }
                        "clear_direction" => {
                            let pid = v["pawn_id"].as_u64().unwrap_or(0) as u32;
                            let r = sim_r.lock().unwrap().clear_direction(pid);
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "clear_direction", r);
                        }
                        "blueprint" => {
                            let x = v["x"].as_i64().unwrap_or(0) as i32;
                            let y = v["y"].as_i64().unwrap_or(0) as i32;
                            let mut g = sim_r.lock().unwrap();
                            let r = if let Some(prefab) = v["prefab"].as_str() {
                                let rot = v["rotation"].as_u64().unwrap_or(0) as u32;
                                g.place_prefab(prefab, x, y, rot).map(|_| ())
                            } else if let (Some(x2), Some(y2)) = (v["x2"].as_i64(), v["y2"].as_i64()) {
                                let st = v["structure"].as_str().unwrap_or("wall");
                                let (xa, xb) = (x.min(x2 as i32), x.max(x2 as i32));
                                let (ya, yb) = (y.min(y2 as i32), y.max(y2 as i32));
                                let mut placed = 0usize;
                                let mut last_err: Option<String> = None;
                                for by in ya..=yb {
                                    for bx in xa..=xb {
                                        match g.place_blueprint(st, bx, by) {
                                            Ok(_) => placed += 1,
                                            Err(e) => last_err = Some(e),
                                        }
                                    }
                                }
                                if placed > 0 || last_err.is_none() {
                                    Ok(())
                                } else {
                                    Err(last_err.unwrap_or_else(|| "cannot place blueprint".into()))
                                }
                            } else {
                                g.place_blueprint(v["structure"].as_str().unwrap_or("wall"), x, y)
                                    .map(|_| ())
                            };
                            drop(g);
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "blueprint", r);
                        }
                        "work" => {
                            let r = sim_r.lock().unwrap().set_work_priority(
                                v["pawn_id"].as_u64().unwrap_or(0) as u32,
                                v["group"].as_str().unwrap_or(""),
                                v["priority"].as_u64().unwrap_or(3) as u8,
                            );
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "work", r);
                        }
                        "area" | "shrink_area"
                        | "stockpile_settings" => {
                            let r = sim_r.lock().unwrap()
                                .apply_zone_cmd(&v).map(|_| ());
                            reply_cmd(&writer_r, "area", r);
                        }
                        "assign" | "schedule" | "crop" => {
                            let r = sim_r.lock().unwrap()
                                .apply_assign_cmd(&v).map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "assign", r);
                        }
                        "tech" => {
                            let r = sim_r
                                .lock()
                                .unwrap()
                                .choose_tech(v["id"].as_str().unwrap_or(""));
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "tech", r);
                        }
                        "prisoner" => {
                            let r = sim_r.lock().unwrap()
                                .apply_prisoner_cmd(&v).map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "prisoner", r);
                        }
                        "cooler_target" => {
                            let r = sim_r.lock().unwrap()
                                .set_cooler_target(
                                    v["x"].as_i64().unwrap_or(0) as i32,
                                    v["y"].as_i64().unwrap_or(0) as i32,
                                    v["target_temp"].as_f64()
                                        .unwrap_or(-5.0) as f32);
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "cooler_target", r);
                        }
                        "cancel_blueprint" => {
                            let mut g = sim_r.lock().unwrap();
                            let r = if let Some(gr) = v["group_id"].as_u64() {
                                g.cancel_blueprint_group(gr as u32).map(|_| ())
                            } else if let (Some(x), Some(y)) = (v["x"].as_i64(), v["y"].as_i64()) {
                                match g
                                    .blueprints
                                    .iter()
                                    .find(|b| !b.done && b.x == x as i32 && b.y == y as i32)
                                    .map(|b| b.id)
                                {
                                    Some(id) => g.cancel_blueprint(id),
                                    None => Err("no pending blueprint here".into()),
                                }
                            } else {
                                g.cancel_blueprint(v["id"].as_u64().unwrap_or(0) as u32)
                            };
                            drop(g);
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "cancel_blueprint", r);
                        }
                        "move_object" => {
                            let r = sim_r.lock().unwrap().order_move_object(
                                v["fx"].as_i64().unwrap_or(0) as i32,
                                v["fy"].as_i64().unwrap_or(0) as i32,
                                v["tx"].as_i64().unwrap_or(0) as i32,
                                v["ty"].as_i64().unwrap_or(0) as i32,
                            ).map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "move_object", r);
                        }
                        "cancel_move_object" => {
                            let r = sim_r.lock().unwrap().cancel_move_object(
                                v["x"].as_i64().unwrap_or(0) as i32,
                                v["y"].as_i64().unwrap_or(0) as i32,
                            );
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "cancel_move_object", r);
                        }
                        "pack_sleeping_bag" => {
                            let r = sim_r.lock().unwrap().pack_sleeping_bag(
                                v["x"].as_i64().unwrap_or(0) as i32,
                                v["y"].as_i64().unwrap_or(0) as i32,
                            ).map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "pack_sleeping_bag", r);
                        }
                        "deploy_sleeping_bag" => {
                            let r = sim_r.lock().unwrap().deploy_sleeping_bag(
                                v["x"].as_i64().unwrap_or(0) as i32,
                                v["y"].as_i64().unwrap_or(0) as i32,
                            ).map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "deploy_sleeping_bag", r);
                        }
                        "goto" => {
                            let r = sim_r.lock().unwrap().order_goto(
                                v["pawn_id"].as_u64().unwrap_or(0) as u32,
                                v["x"].as_i64().unwrap_or(0) as i32,
                                v["y"].as_i64().unwrap_or(0) as i32,
                            );
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "goto", r);
                        }
                        "seed" => {
                            // import validates in core and
                            // returns the seed; host new-games it
                            let mut g = sim_r.lock().unwrap();
                            let r = g.apply_seed_cmd(&v);
                            if v["op"].as_str() == Some("import") {
                                if let Some(seed) = r.as_ref().ok()
                                    .and_then(|x| x["world_seed"]
                                        .as_u64()) {
                                    if let Ok(new) = fresh_sim(
                                        seed, Some(&g), None) {
                                        *g = new;
                                    }
                                }
                            }
                            drop(g);
                            notify_gen(&tick_gen_r);
                            let reply = match r {
                                Ok(res) => serde_json::json!({
                                    "type": "cmd_reply",
                                    "cmd": "seed", "ok": true,
                                    "result": res }),
                                Err(e) => serde_json::json!({
                                    "type": "cmd_reply",
                                    "cmd": "seed", "ok": false,
                                    "error": e }),
                            };
                            let _ = send_line(&writer_r,
                                              &reply.to_string());
                        }
                        "trade" | "animal" | "faction" | "leader" | "rescue" | "expedition" | "incident" | "pawn" | "combat" | "tutorial" => {
                            let mut g = sim_r.lock().unwrap();
                            let r = match msg_type {
                                "combat" => g.apply_combat_cmd(&v),
                                "tutorial" => g.apply_tutorial_cmd(&v),
                                "trade" => g.apply_trade_cmd(&v),
                                "animal" => g.apply_animal_cmd(&v),
                                "leader" => g.apply_leader_cmd(&v),
                                "rescue" => g.apply_pawn_cmd(
                                    &serde_json::json!({"type": "rescue",
                                        "pawn_id": v["pawn_id"],
                                        "rescuer_id": v["rescuer_id"]})),
                                "expedition" => g.apply_expedition_cmd(&v),
                                "incident" => g.apply_incident_cmd(&v),
                                "pawn" => g.apply_pawn_cmd(&v),
                                _ => g.apply_faction_cmd(&v),
                            };
                            drop(g);
                            notify_gen(&tick_gen_r);
                            let reply = match r {
                                Ok(res) => serde_json::json!({
                                    "type": "cmd_reply",
                                    "cmd": msg_type, "ok": true,
                                    "result": res }),
                                Err(e) => serde_json::json!({
                                    "type": "cmd_reply",
                                    "cmd": msg_type, "ok": false,
                                    "error": e }),
                            };
                            let _ = send_line(&writer_r,
                                              &reply.to_string());
                        }
                        "draft" | "medical_policy" => {
                            let r = sim_r.lock().unwrap()
                                .apply_pawn_cmd(&v).map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, msg_type, r);
                        }
                        "cancel_job" => {
                            let r = sim_r
                                .lock()
                                .unwrap()
                                .cancel_pawn_job(v["pawn_id"].as_u64().unwrap_or(0) as u32)
                                .map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "cancel_job", r);
                        }
                        "delete_zone" => {
                            let r = sim_r
                                .lock()
                                .unwrap()
                                .delete_zone(
                                    v["x"].as_i64().unwrap_or(0) as i32,
                                    v["y"].as_i64().unwrap_or(0) as i32,
                                )
                                .map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "delete_zone", r);
                        }
                        "erase" => {
                            let _ = sim_r.lock().unwrap().erase_rect(
                                v["x"].as_i64().unwrap_or(0) as i32,
                                v["y"].as_i64().unwrap_or(0) as i32,
                                v["x2"].as_i64().unwrap_or(0) as i32,
                                v["y2"].as_i64().unwrap_or(0) as i32,
                            );
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "erase", Ok(()));
                        }
                        "designate" | "cancel_designation" | "prioritize" => {
                            let r = sim_r.lock().unwrap().apply_designation_cmd(&v).map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, msg_type, r);
                        }
                        "bill" => {
                            let r = sim_r.lock().unwrap().apply_bill_cmd(&v).map(|_| ());
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "bill", r);
                        }
                        "set_locale" => {
                            let lang = v["lang"].as_str().unwrap_or("zh-Hant");
                            apply_sim_locale(&mut sim_r.lock().unwrap(), lang);
                            notify_gen(&tick_gen_r);
                            reply_cmd(&writer_r, "set_locale", Ok(()));
                        }
                        "ai_config" => {
                            let cmd = serde_json::json!({
                                "op": "config",
                                "config": normalize_ai_config(v["config"].clone()),
                            });
                            let r = sim_r.lock().unwrap().apply_ai_cmd(&cmd);
                            notify_gen(&tick_gen_r);
                            let reply = match r {
                                Ok(res) => serde_json::json!({
                                    "type": "ai_reply",
                                    "op": "config",
                                    "ok": true,
                                    "result": res,
                                }),
                                Err(e) => serde_json::json!({
                                    "type": "ai_reply",
                                    "op": "config",
                                    "ok": false,
                                    "error": e,
                                }),
                            };
                            let _ = send_line(&writer_r, &reply.to_string());
                        }
                        "ai_manual" => {
                            let cmd = serde_json::json!({
                                "op": "manual",
                                "pawn_id": v["pawn_id"],
                            });
                            let r = sim_r.lock().unwrap().apply_ai_cmd(&cmd);
                            notify_gen(&tick_gen_r);
                            let reply = match r {
                                Ok(res) => serde_json::json!({
                                    "type": "ai_reply",
                                    "op": "manual",
                                    "ok": true,
                                    "result": res,
                                }),
                                Err(e) => serde_json::json!({
                                    "type": "ai_reply",
                                    "op": "manual",
                                    "ok": false,
                                    "error": e,
                                }),
                            };
                            let _ = send_line(&writer_r, &reply.to_string());
                        }
                        "ai_test" => {
                            let cfg_val = normalize_ai_config(v["config"].clone());
                            let sim_t = sim_r.clone();
                            let writer_t = writer_r.clone();
                            std::thread::spawn(move || {
                                let mut cfg: AiConfig =
                                    serde_json::from_value(cfg_val).unwrap_or_default();
                                if cfg.api_key.is_empty() {
                                    cfg.api_key = sim_t.lock().unwrap().ai_config.api_key.clone();
                                }
                                cfg.timeout_ms = cfg.timeout_ms.clamp(1_000, 120_000);
                                let r = cfg
                                    .validate()
                                    .and_then(|()| OpenAiCompatibleProvider::new(cfg).test_connection());
                                let reply = match r {
                                    Ok(models) => serde_json::json!({
                                        "type": "ai_reply",
                                        "op": "test",
                                        "ok": true,
                                        "models": models,
                                    }),
                                    Err(e) => serde_json::json!({
                                        "type": "ai_reply",
                                        "op": "test",
                                        "ok": false,
                                        "error": e,
                                    }),
                                };
                                let _ = send_line(&writer_t, &reply.to_string());
                            });
                        }
                        "save" => {
                            let op = v["op"].as_str().unwrap_or("").to_string();
                            let slot = v["slot"].as_str().unwrap_or("").to_string();
                            let r: Result<serde_json::Value, String> = match op.as_str() {
                                "list" => {
                                    let g = sim_r.lock().unwrap();
                                    Ok(serde_json::json!({"slots": list_slots(),
                                        "settings": {"mode": g.save_settings.mode,
                                                     "autosave": g.save_settings.autosave}}))
                                }
                                "save" => write_slot(&sim_r.lock().unwrap(), &slot),
                                "load" => match std::fs::read_to_string(slot_path(&slot)) {
                                    Err(_) => Err(format!("no save slot {slot}")),
                                    Ok(text) => {
                                        let mut g = sim_r.lock().unwrap();
                                        if g.save_settings.mode == "ironman" && slot != "ironman" {
                                            Err("ironman mode: only the ironman slot".into())
                                        } else {
                                            let prev_ai = g.ai_config.clone();
                                            let r = g.apply_save_cmd(&serde_json::json!(
                                                {"op": "import", "data": text}));
                                            if r.is_ok() {
                                                if prev_ai.enabled
                                                    || !prev_ai.model.is_empty()
                                                    || !prev_ai.api_key.is_empty()
                                                {
                                                    g.ai_config = prev_ai;
                                                }
                                            }
                                            r
                                        }
                                    }
                                },
                                "delete" => {
                                    if !valid_slot(&slot) {
                                        Err("invalid slot name".into())
                                    } else {
                                        std::fs::remove_file(slot_path(&slot))
                                            .map(|_| serde_json::json!({"deleted": slot.clone()}))
                                            .map_err(|_| format!("no save slot {slot}"))
                                    }
                                }
                                "export" => {
                                    if slot.is_empty() {
                                        sim_r.lock().unwrap().apply_save_cmd(
                                            &serde_json::json!({"op": "export"}))
                                    } else {
                                        std::fs::read_to_string(slot_path(&slot))
                                            .map(|text| serde_json::json!(
                                                {"slot": slot.clone(), "file": text}))
                                            .map_err(|_| format!("no save slot {slot}"))
                                    }
                                }
                                "import" => {
                                    let mut g = sim_r.lock().unwrap();
                                    let prev_ai = g.ai_config.clone();
                                    let r = g.apply_save_cmd(&v);
                                    if r.is_ok() {
                                        if prev_ai.enabled
                                            || !prev_ai.model.is_empty()
                                            || !prev_ai.api_key.is_empty()
                                        {
                                            g.ai_config = prev_ai;
                                        }
                                    }
                                    r
                                }
                                "settings" => {
                                    let r = sim_r.lock().unwrap().apply_save_cmd(&v);
                                    if r.is_ok() {
                                        let _ = std::fs::create_dir_all(save_dir());
                                        let _ = std::fs::write(
                                            save_dir().join("settings.json"),
                                            serde_json::json!({"mode": v["mode"],
                                                "autosave": v["autosave"]}).to_string());
                                    }
                                    r
                                }
                                _ => Err(format!("unknown save op {op}")),
                            };
                            if matches!(op.as_str(), "load" | "import" | "settings") && r.is_ok() {
                                notify_gen(&tick_gen_r);
                            }
                            let reply = match r {
                                Ok(res) => serde_json::json!({"type": "save_reply",
                                    "op": op, "ok": true, "result": res}),
                                Err(e) => serde_json::json!({"type": "save_reply",
                                    "op": op, "ok": false, "error": e}),
                            };
                            let _ = send_line(&writer_r, &reply.to_string());
                        }
                        "new_game" => {
                            let seed = v["seed"].as_u64().unwrap_or(42);
                            let r = {
                                let mut g = sim_r.lock().unwrap();
                                match character_selection_from_json(&v)
                                    .and_then(|sel| map_options_from_json(&v)
                                        .and_then(|(size, map_type)|
                                            fresh_sim_map(seed,
                                                Some(&g),
                                                sel.as_deref(),
                                                size, &map_type))) {
                                    Ok(new) => { *g = new; Ok(()) }
                                    Err(e) => Err(e),
                                }
                            };
                            if r.is_ok() { notify_gen(&tick_gen_r); }
                            reply_cmd(&writer_r, "new_game", r);
                        }
                        _ => {}
                    }
                }
            });

            // writer loop: Option D SyncSession (snapshot_v2 + hot/cold pawn
            // diffs + incremental static objects). Release sim lock before
            // serializing and writing to TCP.
            let mut sync = nuwa_core::SyncSession::new();
            let mut initialized = false;
            let mut last_gen = u64::MAX;
            let mut last_sp = u32::MAX;
            loop {
                {
                    let (lock, cvar) = &*tick_gen_w;
                    let mut gen = lock.lock().unwrap();
                    while *gen == last_gen
                        && *speed.lock().unwrap() == last_sp {
                        let (g2, _) = cvar.wait_timeout(gen,
                            std::time::Duration::from_millis(250))
                            .unwrap();
                        gen = g2;
                        if !initialized { break; }
                    }
                    last_gen = *gen;
                }
                let sp = *speed.lock().unwrap();
                last_sp = sp;
                let (frame, _is_diff) = {
                    let s = sim.lock().unwrap();
                    sync.next_frame(&s, sp)
                };
                initialized = true;
                let snap = frame.to_json_string(Some("snapshot"), Some("snapshot_diff"));
                if !send_line(&writer, &snap) {
                    break;
                }
            }
        });
    }
}
