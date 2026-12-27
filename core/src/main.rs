use nuwa_core::{replay, Sim};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let workshop = include_str!("../../mods/survival-workshop/actions.json");
    let mut sim = Sim::new(42);
    sim.load_mod_actions(workshop).expect("workshop mod loads");
    // demo social loop: Mei promises Jun clean water
    sim.propose_commitment(0, 1, "example.survival_workshop:purify_water", 500).unwrap();
    if args.get(1).map(|s| s.as_str()) == Some("--snapshot") {
        let ticks: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(600);
        sim.run(ticks);
        let path = args.get(2).map(|s| s.as_str()).unwrap_or("snapshot.json");
        std::fs::write(path, serde_json::to_string(&sim.snapshot()).unwrap()).unwrap();
        println!("snapshot at tick {} -> {}", sim.tick, path);
        return;
    }
    println!("tools exposed to AI: {:?}", sim.registry.ids());
    sim.run(3000);
    for p in &sim.pawns {
        println!("{} alive={} hunger={:.0} sleep={:.0} mood={:.0}", p.name, p.alive, p.hunger, p.sleep, p.mood);
    }
    println!("stock: {:?}", sim.stock);
    println!("commitments: {:?}", sim.commitments);
    println!("Jun->Mei trust {:.0} (asymmetric; Mei->Jun {:.0})", sim.rel(1, 0).trust, sim.rel(0, 1).trust);
    println!("tick {} hash {:#018x} log entries {}", sim.tick, sim.state_hash(), sim.log.len());
    let replayed = replay(42, &[workshop], &sim.log.clone(), 3000).expect("replay");
    println!("replay hash {:#018x} match={}", replayed.state_hash(), replayed.state_hash() == sim.state_hash());
}
