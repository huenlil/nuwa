//! Browser client server: std-only HTTP. GET / = page,
//! GET /assets-js/<name>.js = split image-asset scripts (T-WEB-01),
//! GET /snapshot[?session=id] = full first, then field-level diffs,
//! POST /intent {pawn_id, action_id}, POST /speed {value}, POST /blueprint {x,y}
//! POST /combat {op:equip|unequip|attack|stop_attack,...}
//! POST /seed {op:export|import|validate,code} (import = new game)
//! POST /tutorial {op:skip|reset|status},
//! POST /new_game {seed, characters?:[id...]} (omitted = opening 3)
use nuwa_core::{character_selection_from_json, map_options_from_json, AiConfig, Intent,
    Locale, MockL3, OpenAiCompatibleProvider, Sim};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

// ---------- save slots (host storage; core owns the rules) ----------
// Files under $NUWA_SAVE_DIR or ./saves: <slot>.json wrapper
// {meta:{slot,day,population,saved_at,mode,...}, data:"<save json>"}.
// Ironman mode: only the "ironman" slot may be written/read.
fn save_dir() -> std::path::PathBuf {
    // Deterministic location (Hu 2026-12-29: autosave seemed to
    // vanish / every launch restarted). Relative ./saves depended
    // on the cwd the server was launched from, so saves landed in
    // different folders. Default is <core>/saves regardless of cwd;
    // NUWA_SAVE_DIR still overrides (tests).
    if let Ok(d) = std::env::var("NUWA_SAVE_DIR") {
        return std::path::PathBuf::from(d);
    }
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if manifest.exists() { manifest.join("saves") }
    else { std::path::PathBuf::from("saves") }
}
fn latest_slot(mode: &str) -> Option<String> {
    // Most recent save for boot autoload. Ironman only ever loads
    // its single slot; free mode loads the newest slot overall
    // (autosave or manual, whichever was written last).
    if mode == "ironman" {
        return slot_path("ironman").exists()
            .then(|| "ironman".to_string());
    }
    list_slots().into_iter().max_by_key(|m| (
        m["saved_at"].as_u64().unwrap_or(0),
        m["tick"].as_u64().unwrap_or(0)))
        .and_then(|m| m["slot"].as_str().map(|x| x.to_string()))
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
    sim.locale = Locale::new("zh-Hant");
    let _ = sim.locale.load(include_str!("../../locales/zh-Hant.json"));
    let _ = sim.locale.load(include_str!("../../../mods/characters/locales/zh-Hant.json"));
    let _ = sim.locale.load(include_str!("../../../mods/tutorial/locales/zh-Hant.json"));
    let _ = sim.locale.load_fallback(include_str!("../../locales/en.json"));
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
    let port: u16 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8080);
    let mut sim = fresh_sim(42, None, None).unwrap();
    // Optional env config for local-model testing, e.g.
    // NUWA_AI_ENDPOINT=http://localhost:11434/v1 NUWA_AI_MODEL=qwen3:8b
    if let Ok(model) = std::env::var("NUWA_AI_MODEL") {
        let cfg = AiConfig { enabled: true,
            endpoint: std::env::var("NUWA_AI_ENDPOINT")
                .unwrap_or_else(|_| "http://localhost:11434/v1".into()),
            model, api_key: std::env::var("NUWA_AI_API_KEY")
                .unwrap_or_default(),
            timeout_ms: std::env::var("NUWA_AI_TIMEOUT_MS").ok()
                .and_then(|v| v.parse().ok()).unwrap_or(30_000),
            temperature: 0.7 };
        match sim.set_ai_config(cfg) {
            Ok(()) => println!("AI enabled: {} {}",
                sim.ai_config.endpoint, sim.ai_config.model),
            Err(e) => println!("AI config error: {e}"),
        }
    }
    // restore persisted save settings (mode/autosave) if present
    if let Ok(text) = std::fs::read_to_string(
        save_dir().join("settings.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            let _ = sim.apply_save_cmd(&serde_json::json!(
                {"op": "settings", "mode": v["mode"],
                 "autosave": v["autosave"]}));
        }
    }
    // Boot autoload (Hu 2026-12-29): resume the most recent save
    // instead of restarting from scratch every launch. A corrupt
    // save is reported and left untouched; fresh start only then.
    if std::env::var("NUWA_NO_AUTOLOAD").is_err() {
        if let Some(slot) = latest_slot(&sim.save_settings.mode) {
            match std::fs::read_to_string(slot_path(&slot)) {
                Ok(text) => {
                    let key = sim.ai_config.api_key.clone();
                    match sim.apply_save_cmd(&serde_json::json!(
                        {"op": "import", "data": text})) {
                        Ok(_) => {
                            if sim.ai_config.api_key.is_empty() {
                                sim.ai_config.api_key = key;
                            }
                            println!("autoloaded save slot {slot} \
                                tick {} day {} population {}",
                                sim.tick,
                                sim.save_meta()["day"],
                                sim.save_meta()["population"]);
                        }
                        Err(e) => println!(
                            "autoload slot {slot} failed: {e} \
                             (starting fresh, file kept)"),
                    }
                }
                Err(e) => println!("autoload read {slot} failed: {e}"),
            }
        } else {
            println!("no save found in {} (fresh start)",
                save_dir().display());
        }
    }
    println!("save dir: {}", save_dir().display());
    let sim = Arc::new(Mutex::new(sim));
    // L3 worker: core queues direction requests on triggers; this
    // thread performs HTTP one at a time (local models are slow)
    // WITHOUT holding the sim lock, then submits raw content back
    // for validation/fallback. Sim never blocks on the model.
    { let sim = sim.clone();
      std::thread::spawn(move || loop {
        let taken = { sim.lock().unwrap().take_ai_requests(1) };
        if taken.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(250));
            continue;
        }
        for payload in taken {
            let cfg = { sim.lock().unwrap().ai_config.clone() };
            let result = if cfg.enabled {
                OpenAiCompatibleProvider::new(cfg.clone())
                    .chat(&payload.messages)
            } else {
                Err("AI disabled; mock direction".to_string())
            };
            let mut g = sim.lock().unwrap();
            match &result {
                Ok(content) => { let _ = g.apply_ai_result(
                    payload.request_id, Ok(content), &cfg.model); }
                Err(e) => { let _ = g.apply_ai_result(
                    payload.request_id, Err(e), &cfg.model); }
            }
        }
      }); }
    let speed = Arc::new(Mutex::new(1u32));
    { let sim = sim.clone(); let speed = speed.clone();
      std::thread::spawn(move || {
        let mut last_periodic = std::time::Instant::now();
        let mut last_periodic_tick = 0u64;
        // Deadline scheduling (see serve.rs): fixed 200ms cadence
        let period = std::time::Duration::from_millis(200);
        let mut deadline = std::time::Instant::now() + period;
        loop {
        let s = *speed.lock().unwrap();
        let mut prepared = None;
        if s > 0 { let mut g = sim.lock().unwrap(); for _ in 0..s { g.step(); }
          // Autosave really writes (Hu 2026-12-29): core cadence
          // (daily/half/event) PLUS a host safety write every 60s
          // of real time whenever autosave is enabled and the
          // world advanced -- a short session must not lose
          // everything because the daily boundary never arrived.
          let periodic = g.save_settings.autosave != "off"
              && g.tick != last_periodic_tick
              && last_periodic.elapsed()
                  >= std::time::Duration::from_secs(60);
          if g.take_autosave_due() || periodic {
            last_periodic = std::time::Instant::now();
            last_periodic_tick = g.tick;
            let slot = if g.save_settings.mode == "ironman" {
                "ironman" } else { "autosave" };
            prepared = Some((slot.to_string(), g.tick,
                             prepare_slot(&g, slot)));
          } }
        if let Some((slot, tick, prep)) = prepared {
            match prep.and_then(|(_, text)| write_prepared(&slot, &text)) {
                Ok(_) => println!("autosaved slot {slot} tick {tick}"),
                Err(e) => println!("autosave failed: {e}"),
            }
        }
        let now = std::time::Instant::now();
        if deadline <= now { deadline = now + period; }
        else {
            std::thread::sleep(deadline - now);
            deadline += period;
        }
        }
      }); }
    // per-browser-session Option D SyncSession (legacy pawns mode by default
    // for web/index.html; pass ?v=2 for pawns_hot/pawns_cold channels).
    let snap_sessions: Arc<Mutex<std::collections::HashMap<
        String, nuwa_core::SyncSession>>> =
        Arc::new(Mutex::new(std::collections::HashMap::new()));
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    println!("nuwa web client on http://127.0.0.1:{port}");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let sim = sim.clone(); let speed = speed.clone();
        let snap_sessions = snap_sessions.clone();
        std::thread::spawn(move || {
            // read full request (save import bodies can be MBs)
            let mut raw: Vec<u8> = vec![];
            let mut buf = [0u8; 16384];
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 { break; }
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw);
                if let Some(pos) = text.find("\r\n\r\n") {
                    let head = &text[..pos];
                    let want: usize = head.lines()
                        .find_map(|l| l.to_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse().ok()))
                        .unwrap_or(0);
                    if raw.len() >= pos + 4 + want { break; }
                }
                if raw.len() > 32 * 1024 * 1024 { break; }
            }
            let req = String::from_utf8_lossy(&raw).to_string();
            let (method, path) = {
                let mut it = req.split_whitespace();
                (it.next().unwrap_or("").to_string(), it.next().unwrap_or("/").to_string())
            };
            let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
            let (path_only, query) = match path.split_once('?') {
                Some((a, b)) => (a.to_string(), b.to_string()),
                None => (path.clone(), String::new()),
            };
            let qparam = |name: &str| query.split('&')
                .filter_map(|kv| kv.split_once('='))
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.to_string());
            let (ctype, payload) = match (method.as_str(), path_only.as_str()) {
                ("GET", "/") => ("text/html; charset=utf-8",
                    include_str!("../../../web/index.html")
                        .replace("__NUWA_VERSION__", nuwa_core::VERSION)),
                // Split base64 image assets (T-WEB-01): the page
                // loads these via <script src="assets-js/...">;
                // whitelist include_str keeps the single-binary
                // server self-contained (no fs path traversal).
                ("GET", p) if p.starts_with("/assets-js/") => (
                    "text/javascript; charset=utf-8",
                    match p {
                        "/assets-js/tiles-assets.js" =>
                            include_str!(
                                "../../../web/assets-js/tiles-assets.js")
                                .to_string(),
                        "/assets-js/animal-frames.js" =>
                            include_str!(
                                "../../../web/assets-js/animal-frames.js")
                                .to_string(),
                        "/assets-js/frames-sprites.js" =>
                            include_str!(
                                "../../../web/assets-js/frames-sprites.js")
                                .to_string(),
                        "/assets-js/char-frames-0.js" =>
                            include_str!(
                                "../../../web/assets-js/char-frames-0.js")
                                .to_string(),
                        "/assets-js/char-frames-1.js" =>
                            include_str!(
                                "../../../web/assets-js/char-frames-1.js")
                                .to_string(),
                        "/assets-js/char-frames-2.js" =>
                            include_str!(
                                "../../../web/assets-js/char-frames-2.js")
                                .to_string(),
                        "/assets-js/char-frames-3.js" =>
                            include_str!(
                                "../../../web/assets-js/char-frames-3.js")
                                .to_string(),
                        _ => "not found".to_string(),
                    }),
                ("GET", "/snapshot") => ("application/json", {
                    match qparam("session")
                        .filter(|id| valid_slot(id)) {
                        // session client: full first, then diffs; &full=1 resets;
                        // &v=2 enables Option D pawns_hot/pawns_cold channels.
                        Some(id) => {
                            let use_v2 = qparam("v").as_deref() == Some("2");
                            let force_full = qparam("full").is_some();
                            let sp = *speed.lock().unwrap();
                            let frame = {
                                let mut sessions = snap_sessions.lock().unwrap();
                                if sessions.len() > 16
                                    && !sessions.contains_key(&id) {
                                    sessions.clear();
                                }
                                let sess = sessions.entry(id).or_insert_with(|| {
                                    if use_v2 { nuwa_core::SyncSession::new() }
                                    else { nuwa_core::SyncSession::new_legacy_pawns() }
                                });
                                if force_full { sess.reset(); }
                                let s = sim.lock().unwrap();
                                let (frame, _) = sess.next_frame(&s, sp);
                                frame
                            };
                            frame.to_json_string(None, None)
                        }
                        None => {
                            let cur = sim.lock().unwrap().snapshot_v2();
                            cur.to_string()
                        }
                    }
                }),
                ("POST", "/intent") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let intent = Intent { pawn_id: v["pawn_id"].as_u64().unwrap_or(0) as u32,
                        action_id: v["action_id"].as_str().unwrap_or("").into(),
                        params: v["params"].clone(), source: "player".into() };
                    let r = sim.lock().unwrap().submit_intent(intent);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/tech") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().choose_tech(v["id"].as_str().unwrap_or(""));
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/prisoner") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().apply_prisoner_cmd(&v);
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/cooler_target") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().set_cooler_target(
                        v["x"].as_i64().unwrap_or(0) as i32,
                        v["y"].as_i64().unwrap_or(0) as i32,
                        v["target_temp"].as_f64().unwrap_or(-5.0)
                            as f32);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/speed") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    *speed.lock().unwrap() = v["value"].as_u64().unwrap_or(1) as u32;
                    ("application/json", "{\"ok\":true}".into())
                }
                ("POST", "/blueprint") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let (x, y) = (v["x"].as_i64().unwrap_or(0) as i32,
                                  v["y"].as_i64().unwrap_or(0) as i32);
                    let mut g = sim.lock().unwrap();
                    // RW box-select deployment (T-WEB-67): x2/y2
                    // drag rect; blocked cells skipped, never
                    // overwritten
                    if v["prefab"].as_str().is_none()
                        && v["x2"].as_i64().is_some() {
                        let r = g.place_blueprint_rect(
                            v["structure"].as_str().unwrap_or("wall"),
                            x, y,
                            v["x2"].as_i64().unwrap_or(x as i64) as i32,
                            v["y2"].as_i64().unwrap_or(y as i64) as i32);
                        ("application/json", match r {
                            Ok((placed, skipped)) =>
                                serde_json::json!({"ok": true,
                                    "placed": placed,
                                    "skipped": skipped}).to_string(),
                            Err(e) => serde_json::json!({"ok": false,
                                "error": e}).to_string(),
                        })
                    } else {
                    let r = if let Some(prefab) = v["prefab"].as_str() {
                        g.place_prefab(prefab, x, y,
                            v["rotation"].as_u64().unwrap_or(0) as u32)
                    } else {
                        g.place_blueprint(v["structure"].as_str().unwrap_or("wall"), x, y)
                    };
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                    }
                }
                ("POST", "/move") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().order_move_object(
                        v["from_x"].as_i64().unwrap_or(0) as i32,
                        v["from_y"].as_i64().unwrap_or(0) as i32,
                        v["x"].as_i64().unwrap_or(0) as i32,
                        v["y"].as_i64().unwrap_or(0) as i32);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/goto") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().order_goto(
                        v["pawn_id"].as_u64().unwrap_or(0) as u32,
                        v["x"].as_i64().unwrap_or(0) as i32,
                        v["y"].as_i64().unwrap_or(0) as i32);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/build") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().order_build(
                        v["pawn_id"].as_u64().unwrap_or(0) as u32,
                        v["x"].as_i64().unwrap_or(0) as i32,
                        v["y"].as_i64().unwrap_or(0) as i32);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/work") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().set_work_priority(
                        v["pawn_id"].as_u64().unwrap_or(0) as u32,
                        v["group"].as_str().unwrap_or(""),
                        v["priority"].as_u64().unwrap_or(3) as u8);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/cancel_blueprint") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let mut g = sim.lock().unwrap();
                    let r = if let Some(gr) = v["group_id"].as_u64() {
                        g.cancel_blueprint_group(gr as u32).map(|_| ())
                    } else if let (Some(x), Some(y)) =
                        (v["x"].as_i64(), v["y"].as_i64()) {
                        match g.blueprints.iter()
                            .find(|b| !b.done && b.x == x as i32 && b.y == y as i32)
                            .map(|b| b.id) {
                            Some(id) => g.cancel_blueprint(id),
                            None => Err("no pending blueprint here".into()),
                        }
                    } else {
                        g.cancel_blueprint(v["id"].as_u64().unwrap_or(0) as u32)
                    };
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/delete_zone") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let mut g = sim.lock().unwrap();
                    let (x, y) = (v["x"].as_i64().unwrap_or(0) as i32,
                                  v["y"].as_i64().unwrap_or(0) as i32);
                    let r = if let (Some(x2), Some(y2)) =
                        (v["x2"].as_i64(), v["y2"].as_i64()) {
                        Ok(g.delete_zone_rect(x, y, x2 as i32, y2 as i32))
                    } else { g.delete_zone(x, y) };
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "deleted": r.as_ref().ok(), "error": r.err()}).to_string())
                }
                ("POST", "/erase") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().erase_rect(
                        v["x"].as_i64().unwrap_or(0) as i32,
                        v["y"].as_i64().unwrap_or(0) as i32,
                        v["x2"].as_i64().unwrap_or(0) as i32,
                        v["y2"].as_i64().unwrap_or(0) as i32);
                    ("application/json", serde_json::json!({"ok": true,
                        "result": r}).to_string())
                }
                ("POST", "/cancel_job") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().cancel_pawn_job(
                        v["pawn_id"].as_u64().unwrap_or(0) as u32);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "cancelled": r.as_ref().ok(), "error": r.err()}).to_string())
                }
                ("POST", "/clear_direction") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().clear_direction(
                        v["pawn_id"].as_u64().unwrap_or(0) as u32);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/cancel_move") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().cancel_move_object(
                        v["x"].as_i64().unwrap_or(0) as i32,
                        v["y"].as_i64().unwrap_or(0) as i32);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/cancel_demolish") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().cancel_demolish(
                        v["x"].as_i64().unwrap_or(0) as i32,
                        v["y"].as_i64().unwrap_or(0) as i32);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                ("POST", "/designate") | ("POST", "/cancel_designation")
                | ("POST", "/prioritize") | ("POST", "/queue") => {
                    let mut v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    v["type"] = serde_json::json!(
                        path.trim_start_matches('/'));
                    let r = sim.lock().unwrap()
                        .apply_designation_cmd(&v);
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/area") | ("POST", "/shrink_area")
                | ("POST", "/stockpile_settings") => {
                    let mut v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    v["type"] = serde_json::json!(
                        path.trim_start_matches('/'));
                    let r = sim.lock().unwrap().apply_zone_cmd(&v);
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/schedule") | ("POST", "/assign")
                | ("POST", "/crop") => {
                    let mut v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    v["type"] = serde_json::json!(
                        path.trim_start_matches('/'));
                    let r = sim.lock().unwrap().apply_assign_cmd(&v);
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                // L3 AI interface: config/manual go through core
                // apply_ai_cmd; test-connection is host-side HTTP.
                ("POST", "/ai/config") | ("POST", "/ai/manual") => {
                    let mut v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    v["op"] = serde_json::json!(
                        path.trim_start_matches("/ai/"));
                    let r = sim.lock().unwrap().apply_ai_cmd(&v);
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/ai/test") => {
                    let v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    let mut cfg: AiConfig = serde_json::from_value(
                        v["config"].clone()).unwrap_or_default();
                    if cfg.api_key.is_empty() {
                        cfg.api_key = sim.lock().unwrap()
                            .ai_config.api_key.clone();
                    }
                    cfg.timeout_ms = cfg.timeout_ms.clamp(1_000, 120_000);
                    let r = cfg.validate().and_then(|()|
                        OpenAiCompatibleProvider::new(cfg)
                            .test_connection());
                    ("application/json", match r {
                        Ok(models) => serde_json::json!({"ok": true,
                            "models": models}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/draft") | ("POST", "/medical_policy") => {
                    let mut v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    v["type"] = serde_json::json!(
                        path.trim_start_matches('/'));
                    let r = sim.lock().unwrap().apply_pawn_cmd(&v);
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/trade") | ("POST", "/animal")
                | ("POST", "/faction") | ("POST", "/leader")
                | ("POST", "/rescue") | ("POST", "/expedition")
                | ("POST", "/incident") | ("POST", "/pawn") => {
                    let v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    let mut g = sim.lock().unwrap();
                    let r = match path.as_str() {
                        "/trade" => g.apply_trade_cmd(&v),
                        "/animal" => g.apply_animal_cmd(&v),
                        "/leader" => g.apply_leader_cmd(&v),
                        "/rescue" => g.apply_pawn_cmd(
                            &serde_json::json!({"type": "rescue",
                                "pawn_id": v["pawn_id"],
                                "rescuer_id": v["rescuer_id"]})),
                        "/expedition" => g.apply_expedition_cmd(&v),
                        "/incident" => g.apply_incident_cmd(&v),
                        "/pawn" => g.apply_pawn_cmd(&v),
                        _ => g.apply_faction_cmd(&v),
                    };
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/dialogue") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().apply_dialogue_cmd(&v);
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/save") => {
                    let v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    let op = v["op"].as_str().unwrap_or("");
                    let slot = v["slot"].as_str().unwrap_or("").to_string();
                    let r: Result<serde_json::Value, String> = match op {
                        "list" => Ok(serde_json::json!(
                            {"slots": list_slots(),
                             "settings": {"mode": sim.lock().unwrap()
                                 .save_settings.mode,
                              "autosave": sim.lock().unwrap()
                                 .save_settings.autosave}})),
                        "save" => write_slot(&sim.lock().unwrap(), &slot),
                        "load" => match std::fs::read_to_string(
                            slot_path(&slot)) {
                            Err(_) => Err(format!("no save slot {slot}")),
                            Ok(text) => {
                                let mut g = sim.lock().unwrap();
                                if g.save_settings.mode == "ironman"
                                    && slot != "ironman" {
                                    Err("ironman mode: only the ironman slot"
                                        .into())
                                } else {
                                    g.apply_save_cmd(&serde_json::json!(
                                        {"op": "import", "data": text}))
                                }
                            }
                        },
                        "delete" => {
                            if !valid_slot(&slot) {
                                Err("invalid slot name".into())
                            } else {
                                std::fs::remove_file(slot_path(&slot))
                                    .map(|_| serde_json::json!(
                                        {"deleted": slot.clone()}))
                                    .map_err(|_| format!(
                                        "no save slot {slot}"))
                            }
                        }
                        "export" => {
                            // slot export, or current state if no slot
                            if slot.is_empty() {
                                sim.lock().unwrap().apply_save_cmd(
                                    &serde_json::json!({"op": "export"}))
                            } else {
                                std::fs::read_to_string(slot_path(&slot))
                                    .map(|text| serde_json::json!(
                                        {"slot": slot.clone(),
                                         "file": text}))
                                    .map_err(|_| format!(
                                        "no save slot {slot}"))
                            }
                        }
                        "import" => sim.lock().unwrap().apply_save_cmd(&v),
                        "settings" => {
                            let r = sim.lock().unwrap()
                                .apply_save_cmd(&v);
                            // persist settings host-side so a server
                            // restart keeps mode/autosave choice
                            if r.is_ok() {
                                let _ = std::fs::create_dir_all(save_dir());
                                let _ = std::fs::write(
                                    save_dir().join("settings.json"),
                                    serde_json::json!({
                                        "mode": v["mode"],
                                        "autosave": v["autosave"]})
                                    .to_string());
                            }
                            r
                        }
                        _ => Err(format!("unknown save op {op}")),
                    };
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/combat") | ("POST", "/tutorial") => {
                    let v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    let mut g = sim.lock().unwrap();
                    let r = if path == "/combat" {
                        g.apply_combat_cmd(&v)
                    } else { g.apply_tutorial_cmd(&v) };
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/seed") => {
                    // import validates in core and returns the
                    // seed; the host starts the new game with it
                    let v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    let mut g = sim.lock().unwrap();
                    let r = g.apply_seed_cmd(&v);
                    if v["op"].as_str() == Some("import") {
                        if let Some(seed) = r.as_ref().ok()
                            .and_then(|x| x["world_seed"].as_u64()) {
                            if let Ok(new) = fresh_sim(
                                seed, Some(&g), None) {
                                *g = new;
                            }
                        }
                    }
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/new_game") => {
                    let v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    let seed = v["seed"].as_u64().unwrap_or(42);
                    let mut g = sim.lock().unwrap();
                    let r = character_selection_from_json(&v)
                        .and_then(|sel| map_options_from_json(&v)
                            .and_then(|(size, map_type)|
                                fresh_sim_map(seed, Some(&g),
                                    sel.as_deref(), size,
                                    &map_type)));
                    ("application/json", match r {
                        Ok(new) => {
                            *g = new;
                            serde_json::json!(
                                {"ok": true, "result": {
                                    "world_seed": g.world_seed,
                                    "share_code": g.share_code(),
                                    "characters": g.pawns.iter()
                                        .filter_map(|p|
                                            p.char_id.clone())
                                        .collect::<Vec<_>>()}})
                                .to_string()
                        }
                        Err(e) => serde_json::json!(
                            {"ok": false, "error": e}).to_string(),
                    })
                }
                ("POST", "/mission") => {
                    let v: serde_json::Value =
                        serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().apply_mission_cmd(&v);
                    ("application/json", match r {
                        Ok(extra) => serde_json::json!({"ok": true,
                            "result": extra}).to_string(),
                        Err(e) => serde_json::json!({"ok": false,
                            "error": e}).to_string(),
                    })
                }
                ("POST", "/bill") => {
                    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                    let r = sim.lock().unwrap().apply_bill_cmd(&v);
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
                }
                _ => ("text/plain", "not found".into()),
            };
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len());
        });
    }
}
