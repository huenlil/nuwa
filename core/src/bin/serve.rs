//! Live core server: JSON-lines over TCP (spec 04A batched snapshot + commands).
//! Client -> core:
//!   {"type":"intent","pawn_id":0,"action_id":"core:chop"}
//!   {"type":"speed","value":3}   (0=pause,1,3,6)
//!   {"type":"clear_direction","pawn_id":0}
//!   {"type":"ai_config","config":{...}}
//!   {"type":"ai_manual","pawn_id":0|null}
//!   {"type":"ai_test","config":{...}}
//! Core -> client:
//!   {"type":"snapshot", ...} every ~200ms
//!   {"type":"ai_reply","op":"config|manual|test","ok":true|false,...}
use nuwa_core::{AiConfig, Intent, Locale, MockL3, OpenAiCompatibleProvider, Sim};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

fn send_line(writer: &Arc<Mutex<TcpStream>>, line: &str) -> bool {
    let Ok(mut w) = writer.lock() else { return false };
    writeln!(w, "{line}").is_ok()
}

fn main() {
    let port: u16 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(17777);
    let workshop = include_str!("../../../mods/survival-workshop/actions.json");
    let chars = include_str!("../../../mods/characters/characters.json");
    let mut sim = Sim::new(42);
    sim.locale = Locale::new("zh-Hant");
    let _ = sim.locale.load(include_str!("../../locales/zh-Hant.json"));
    let _ = sim.locale.load(include_str!("../../../mods/characters/locales/zh-Hant.json"));
    let _ = sim.locale.load_fallback(include_str!("../../locales/en.json"));
    sim.load_mod_actions(workshop).unwrap();
    sim.load_characters(chars).unwrap();
    for i in 0..8 {
        let _ = sim.apply_l3_direction(i, &MockL3);
    }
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

    let sim = Arc::new(Mutex::new(sim));
    // L3 worker: perform HTTP calls one at a time WITHOUT holding the sim lock.
    {
        let sim = sim.clone();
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
        });
    }

    let speed = Arc::new(Mutex::new(1u32));
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    println!("nuwa-core serving on 127.0.0.1:{port}");
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let sim = sim.clone();
        let speed = speed.clone();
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
            std::thread::spawn(move || {
                for line in reader.lines() {
                    let Ok(line) = line else { break };
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                    match v["type"].as_str() {
                        Some("intent") => {
                            let intent = Intent {
                                pawn_id: v["pawn_id"].as_u64().unwrap_or(0) as u32,
                                action_id: v["action_id"].as_str().unwrap_or("").into(),
                                params: serde_json::json!({}),
                                source: "player".into(),
                            };
                            let mut s = sim_r.lock().unwrap();
                            if let Err(e) = s.submit_intent(intent) {
                                eprintln!("intent rejected: {e}");
                            }
                        }
                        Some("speed") => {
                            *speed_r.lock().unwrap() = v["value"].as_u64().unwrap_or(1) as u32;
                        }
                        Some("clear_direction") => {
                            let pid = v["pawn_id"].as_u64().unwrap_or(0) as u32;
                            let mut s = sim_r.lock().unwrap();
                            if let Err(e) = s.clear_direction(pid) {
                                eprintln!("clear_direction rejected: {e}");
                            }
                        }
                        Some("ai_config") => {
                            let cmd = serde_json::json!({
                                "op": "config",
                                "config": v["config"],
                            });
                            let r = sim_r.lock().unwrap().apply_ai_cmd(&cmd);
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
                        Some("ai_manual") => {
                            let cmd = serde_json::json!({
                                "op": "manual",
                                "pawn_id": v["pawn_id"],
                            });
                            let r = sim_r.lock().unwrap().apply_ai_cmd(&cmd);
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
                        Some("ai_test") => {
                            let cfg_val = v["config"].clone();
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
                        _ => {}
                    }
                }
            });

            // writer loop: advance sim, broadcast batched snapshot
            loop {
                let sp = *speed.lock().unwrap();
                let snap = {
                    let mut s = sim.lock().unwrap();
                    for _ in 0..sp {
                        s.step();
                    }
                    let mut v = s.snapshot();
                    v["type"] = serde_json::json!("snapshot");
                    v["speed"] = serde_json::json!(sp);
                    v.to_string()
                };
                if !send_line(&writer, &snap) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        });
    }
}
