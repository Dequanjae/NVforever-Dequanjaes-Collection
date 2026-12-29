# FNForever-Movement

Independent Quake-style movement, native gamepad jumping/crouch/slide and procedural body poses for **stock NVForever 0.10.1**. A sandboxed Rust/WebAssembly Code Mod — no DLL, no original FalloutNV.exe hooks. This folder is part of **Dequanjae/NVforever-Dequanjaes-Collection**; install it from the collection, not the standalone repository.

Independent from [FNForever-Delirium](https://github.com/Dequanjae/FNForever-Delirium), but both mods ship together in the collection. Enable one or both; they do not depend on each other.

## Install through the NVForever launcher

1. Open the launcher's **Code Mods → Add Source…**
2. Enter **`Dequanjae/NVforever-Dequanjaes-Collection`** and confirm the third-party source.
3. Select **NVForever Movement**, review its permissions, install and enable it.
4. If a previous manual `codemods/nvforever-movement` folder exists, move it to a backup outside `codemods` so the launcher can own the installation. Do not enable duplicate versions.

The standalone `FNForever-Movement` repository still exists for existing installs but is not an install source for new installs; the launcher should use the collection.

## Permissions

`anim.assets`, `anim.movement`, `anim.pose`, `config`, `events`, `game.read`, `game.write`, `physics.write`, `script.functions`

## Features

- Opt-in Quake-style ground/air acceleration and friction with bounded settings.
- Native Jump (vault/grab, Jump again to climb) and Sneak (drop/slide).
- Analog gamepad support — no dodge feature by design.
- Procedural first-person body poses for slide and vault.
- Eight in-game settings (friction, acceleration, speed caps, slide feel).
- `VM_Enable`, `VM_Disable`, `VM_Status` console functions.

## Validation and limits

0.4.0 pinned the vendored SDK byte-for-byte to official NVForever 0.10.1 (revision `9380034384a0e8ba3191b77e655a24ff7ac1f167`), passed native test suites and the official `fnvtool codemod check`, and passed an isolated stock-engine slide fixture (root-manifest package, exit 0, all markers, screenshots observed). This is limited evidence: not exhaustive movement testing, no Windows testing, and the user's actual Amethyst profile install is unverified. Headless Gamescope teardown still prints a compositor `Broken pipe` after successful engine exit.

## Build from source

```sh
cd mods/nvforever-movement
cargo test --offline --locked
cargo build --offline --locked --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/nvforever_movement.wasm mod.wasm
/path/to/fnvtool codemod check .
```

Registry dependencies are vendored under `vendor/registry` for offline builds.

## License

GPL-3.0-only. See [LICENSE](mods/nvforever-movement/LICENSE) and [third-party notices](mods/nvforever-movement/THIRD_PARTY_NOTICES.md). Not affiliated with Bethesda or the upstream NVForever project.