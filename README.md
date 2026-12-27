# Nuwa (codename)

AI-driven colony simulation. Post-apocalyptic rebuilding where human survivors,
old-world AIs, robots, and uploaded minds live together — and every colonist
can be driven by an LLM issuing intents, validated and executed by a
deterministic simulation core.

- **Codename**: Nuwa （女媧） — formal title TBD after art/style direction is set; English-first naming.
- **Status**: specification phase. Architecture spec v1.6 complete (ADR-01..25).
- **Core ideas**:
  - Three-layer brain: LLM intents -> Utility AI/GOAP -> deterministic sim. LLM never controls tick-by-tick or writes world state.
  - Action Registry: any mod-registered action is automatically exposed to AI as a tool.
  - Social core: multi-dimensional asymmetric relationships, commitments, knowledge/gossip.
  - Customization: data Defs, declarative patches, sandboxed WASM plugins, AI Packs. No DLLs, no Harmony-style patching.
  - Player-supplied API key + local models; fully playable without AI.
- **Tech direction**: Rust simulation core + Godot client.
- **Business model**: buy-to-own + DLC.

## Layout

- `core/` — Rust deterministic simulation core (planned)
- `client/` — Godot client (planned)
- `mods/` — example mods (planned)
- `schemas/` — JSON Schemas for Defs/manifests (planned)
- `docs/` — decisions log and design documents

See `docs/decisions.md` for the decision record.
