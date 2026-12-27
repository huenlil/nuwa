//! Live core server: JSON-lines over TCP (spec 04A batched snapshot + commands).
//! Client -> core: {"type":"intent","pawn_id":0,"action_id":"core:chop"}
//!                 {"type":"speed","value":3}   (0=pause,1,3,6)
//! Core -> client: {"type":"snapshot", ...} every few ticks
use nuwa_core::{Intent, Locale, Sim};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

fn main() {
    let port: u16 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(7777);
    let workshop = include_str!("../../../mods/survival-workshop/actions.json");
    let chars = include_str!("../../../mods/characters/characters.json");
    let mut sim = Sim::new(42);
    sim.locale = Locale::new("zh-Hant");
    let _ = sim.locale.load(include_str!("../../locales/zh-Hant.json"));
    let _ = sim.locale.load(include_str!("../../../mods/characters/locales/zh-Hant.json"));
    let _ = sim.locale.load_fallback(include_str!("../../locales/en.json"));
    sim.load_mod_actions(workshop).unwrap();
    sim.load_characters(chars).unwrap();
    let sim = Arc::new(Mutex::new(sim));
    let speed = Arc::new(Mutex::new(1u32));

    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    println!("nuwa-core serving on 127.0.0.1:{port}");
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let sim = sim.clone(); let speed = speed.clone();
        std::thread::spawn(move || {
            let mut writer = stream.try_clone().unwrap();
            let reader = BufReader::new(stream);
            // reader thread: commands
            let sim_r = sim.clone(); let speed_r = speed.clone();
            std::thread::spawn(move || {
                for line in reader.lines() {
                    let Ok(line) = line else { break };
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                    match v["type"].as_str() {
                        Some("intent") => {
                            let intent = Intent {
                                pawn_id: v["pawn_id"].as_u64().unwrap_or(0) as u32,
                                action_id: v["action_id"].as_str().unwrap_or("").into(),
                                params: serde_json::json!({}), source: "player".into(),
                            };
                            let mut s = sim_r.lock().unwrap();
                            if let Err(e) = s.submit_intent(intent) { eprintln!("intent rejected: {e}"); }
                        }
                        Some("speed") => { *speed_r.lock().unwrap() = v["value"].as_u64().unwrap_or(1) as u32; }
                        _ => {}
                    }
                }
            });
            // writer loop: advance sim, broadcast batched snapshot
            loop {
                let sp = *speed.lock().unwrap();
                let snap = {
                    let mut s = sim.lock().unwrap();
                    for _ in 0..sp { s.step(); }
                    let mut v = s.snapshot();
                    v["type"] = serde_json::json!("snapshot");
                    v["speed"] = serde_json::json!(sp);
                    v.to_string()
                };
                if writeln!(writer, "{snap}").is_err() { break; }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        });
    }
}
