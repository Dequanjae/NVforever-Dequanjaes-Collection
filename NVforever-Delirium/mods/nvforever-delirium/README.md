# NVForever Delirium 0.8.0 — stock v0.10.1 motors, experimental

**This build runs on unmodified NVForever v0.10.1. No custom engine or native mod DLL is required.** It uses actual YoucefNabil Delirium behavior code, but changes coupling to native positional joint motors. It is not exact torque FOLLOW or a finished Euphoria overhaul.

## Installation

Use only one installation route and disable older versions to avoid duplicate IDs.

### NVForever launcher (recommended)

1. Open the launcher's **Code Mods → Add Source…**
2. Add **`Dequanjae/NVforever-Dequanjaes-Collection`** and confirm the third-party source.
3. Select **Delirium Character Controller — Experimental**, review its permissions, install and enable it.
4. If a previous manual `codemods/nvforever-delirium` folder exists, move it outside `codemods` first so the launcher owns the installation. Do not enable duplicate versions.

The runtime package is `nvforever-delirium-0.8.0.zip` from the collection's v0.8.1 release. The standalone `FNForever-Delirium` URL is not an install source for new installs. The catalog does not establish that existing Amethyst launch/discovery is fixed; test in a disposable save.

### Manual native-home install

Extract the same `nvforever-delirium-0.8.0.zip` into a folder named `nvforever-delirium` under the ACTIVE NVForever home's lowercase `codemods` folder. Final path:

```text
<active NVForever home>/
└── codemods/
    └── nvforever-delirium/
        ├── codemod.toml
        ├── mod.wasm
        ├── README.md
        ├── LICENSE
        └── LICENSE.md (if present)
```

This is NVForever's own home, not the original Fallout New Vegas Data folder. A manager may select a different home from a standalone launch. The ZIP is flat; do not add an extra project folder. Review permissions and enable the mod on NVForever's Code Mods page.

### Data-root manager install

The runtime ZIP is flat, not a Data-root wrapper. For a manager/Data-root install, create `NVForever/CodeMods/nvforever-delirium/` and copy the ZIP contents into that folder; do not nest a second `nvforever-delirium`. Normal mod-layer discovery of these exact component bytes was tested without `--codemod`. No live manager GUI install was performed. The launcher route remains preferred because it handles source, checksums and permissions.

## What the motor port changes

- Actual Delirium Agent/Character still handles reaction/balance behavior. Character::pose converts effector desired angles into canonical targets. Direct authored mapping converts those to parent-relative host BONE rotations; virtual joints contribute through their chains.
- Target error is limited to 0.25 radians relative to measured pose. Authored native settings are stiffness 30, damping 6 and cap 20. These are motor-servo settings, not an exact conversion of Delirium's raw torque or external forces.
- The official v0.10.1 guest SDK is used. There are no physical-rig-dynamics imports. Native body_states supplies bone poses; bone-origin velocities are estimated from pose history, not confused with COM velocities. No individual COM/inertia measurements are claimed.
- Gameplay publishes stock owned rig tokens through a validated anim-assets cache roster to the separate motion VM. Native mode changes use ordered commands and a delayed motor callback, not unavailable measured mode flags.
- Delirium raw force/torque outputs are NOT sent to the host in this mode. The previous measured-inertia whole-body impulse bound therefore does not apply. Stock physics handles joint limits and motors; broad calibration remains pending.

## Automatic NPCs and controls

Scans every 0.5 seconds within 2100 game units (30 m), capped at four owned living/loaded/enabled NPCs. Each compatible actor has its own Agent, hit queue, reference, phase and recovery state. An immutable compatible rig definition is still shared; arbitrary skeleton/scale support is not established.

Automatic discovery starts enabled. `DV_Status` prints selected IDs/count; `DV_Auto 0` stops and releases all; `DV_Detach` also stops/releases. `DV_Attach` remains a manual diagnostic and stops future automatic scans.

## Observed checks

The official Linux v0.10.1 archive was downloaded separately and matched its published SHA256SUMS. Installed engines, manager staging, profiles and saves were not modified. Native suites, release WASM and stock fnvtool check passed. The component has no custom dynamics import.

Stock game fixtures passed both normal Data-root mod-layer discovery and direct home/codemods discovery, without --codemod. Three Agents initialized automatically. Actual shots on two NPCs each queued 17 motor targets, had overlapping Reacting phases and returned to Balancing; disabling discovery released all. Response/post-release frames were inspected: intact models and standing after release. This proves neither continuous physical stepping nor return fire; AI was disabled. Queued-target acceptance does not acknowledge application to every individual joint.

Game/verifier exit was 0 with no missing/fatal/phase errors. The outer headless Gamescope compositor crashed after the game exited (139), so its overall wrapper is not a clean pass. An earlier bootstrap log printed count=0; verification was strengthened to require nonempty target counts per hit actor. See VALIDATION_0_8.json.

## Remaining limits

Upright pelvis is anchored; reaction-time aim uses a saved native reference, not live tracking. Wound clutching, physical crawl/get-up, convincing free-root steps, varied-rig/crowd/stair/long-session behavior and normal Amethyst launch need work. Native get-up remains animation-driven fallback. Betterer support smoothing is used, not ARDY inference or full foot IK. Only Linux runtime was exercised; Windows was not tested.

## Source/build

```sh
cargo test --locked --offline
cargo build --locked --offline --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/nvforever_delirium.wasm mod.wasm
/path/to/official/v0.10.1/fnvtool codemod check .
python tests/test_smoke_checks.py
```

Offline commands need cached registry dependencies. Source ZIP includes vendored path dependencies, not an independently validated offline registry mirror. GPL-3.0-only combined mod; preserve upstream notices. LICENSE.md in the native ZIP contains dependency notices. PROVENANCE.md and VALIDATION_0_8.json accompany the Data-root/source distributions. No game meshes, clips, game-derived geometry fixtures or model weights are bundled. Prior 0.7.0 is immutable rollback.