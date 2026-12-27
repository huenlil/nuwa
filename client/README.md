# Nuwa client (Godot 4.3)

MVP: renders `snapshot.json` exported by the Rust core. No authoritative
state in the client (spec ch. 4A).

```sh
cd ../core && cargo run -- --snapshot ../client/snapshot.json 600
godot --path .        # or open this folder in the Godot editor
```
