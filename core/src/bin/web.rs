//! Browser client server: std-only HTTP. GET / = page, GET /snapshot,
//! POST /intent {pawn_id, action_id}, POST /speed {value}, POST /blueprint {x,y}
use nuwa_core::{AiConfig, Intent, Locale, MockL3,
    OpenAiCompatibleProvider, Sim};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

fn main() {
    let port: u16 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8080);
    let mut sim = Sim::new(42);
    sim.locale = Locale::new("zh-Hant");
    let _ = sim.locale.load(include_str!("../../locales/zh-Hant.json"));
    let _ = sim.locale.load(include_str!("../../../mods/characters/locales/zh-Hant.json"));
    let _ = sim.locale.load_fallback(include_str!("../../locales/en.json"));
    sim.load_mod_actions(include_str!("../../../mods/survival-workshop/actions.json")).unwrap();
    sim.load_characters(include_str!("../../../mods/characters/characters.json")).unwrap();
    for i in 0..8 { let _ = sim.apply_l3_direction(i, &MockL3); }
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
      std::thread::spawn(move || loop {
        let s = *speed.lock().unwrap();
        if s > 0 { let mut g = sim.lock().unwrap(); for _ in 0..s { g.step(); } }
        std::thread::sleep(std::time::Duration::from_millis(200));
      }); }
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    println!("nuwa web client on http://127.0.0.1:{port}");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let sim = sim.clone(); let speed = speed.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let (method, path) = {
                let mut it = req.split_whitespace();
                (it.next().unwrap_or("").to_string(), it.next().unwrap_or("/").to_string())
            };
            let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
            let (ctype, payload) = match (method.as_str(), path.as_str()) {
                ("GET", "/") => ("text/html; charset=utf-8",
                    include_str!("../../../web/index.html").to_string()),
                ("GET", "/snapshot") => ("application/json", {
                    sim.lock().unwrap().snapshot().to_string()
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
                    let r = if let Some(prefab) = v["prefab"].as_str() {
                        g.place_prefab(prefab, x, y,
                            v["rotation"].as_u64().unwrap_or(0) as u32)
                    } else {
                        g.place_blueprint(v["structure"].as_str().unwrap_or("wall"), x, y)
                    };
                    ("application/json", serde_json::json!({"ok": r.is_ok(),
                        "error": r.err()}).to_string())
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
