# FNForever-Delirium

Experimental Delirium-powered NPC physical hit reactions for **stock NVForever 0.10.1**. This collection is the canonical source; it was converted from `Dequanjae/FNForever-Delirium` and renamed. The engine and code-mod ID remain `NVForever` and `nvforever-delirium`.

This is a sandboxed Rust/WebAssembly Code Mod, not a DLL or an original FalloutNV.exe mod. It uses actual YoucefNabil Delirium Agent/Character code with stock joint-motor targets. It is not a finished Euphoria overhaul.

## Install through the NVForever launcher

Add the published source in the launcher:

1. Open the NVForever launcher's **Code Mods → Add Source…**.
2. Add **`Dequanjae/NVforever-Dequanjaes-Collection`** and confirm the third-party source.
3. Select **Delirium Character Controller — Experimental**, review its permissions, and install/enable it.
4. Launch NVForever and load a disposable test save.

Do not enable duplicate installations. If a previous manual `codemods/nvforever-delirium` installation prevents the browser from installing, close the game and move that folder to a backup location **outside `codemods`** first. Do not delete saves or copy another mod's source receipt.

The `v0.8.1` catalog points to this collection for both mods. The old `FNForever-Delirium` URL redirects, but launcher origin validation may not follow redirects; use the collection for new installs. The catalog does not establish that the user's existing Amethyst launch/discovery problem is fixed; an actual launcher install and gameplay check are still required.

## Permissions

- `game.read`: inspect nearby actors and their state.
- `events`: receive gameplay events, including hits.
- `script.functions`: provide `DV_` diagnostic/control commands.
- `physics.rig`: attach and control physical rigs through the supported API.
- `anim.pose`: work with native animation pose references.
- `anim.assets`: use animation assets/cache integration.

The mod is disabled until its requested permissions are accepted.

## Behavior and controls

Automatic discovery scans every 0.5 seconds within 2100 game units (about 30 metres), capped at four living, loaded, enabled NPCs. Compatible NPCs receive independent controllers.

- `DV_Status`: report selected NPC IDs/count.
- `DV_Auto 0`: stop discovery and release controlled NPCs.
- `DV_Auto 1`: resume automatic discovery.
- `DV_Detach`: stop and release all.

Native stagger suppression is scoped to successfully controlled NPCs; this is not global removal of game animations. Visible reaction to every bullet in normal combat has not been demonstrated.

## Validation and limits

Version 0.8.0 previously passed native tests, the official Linux 0.10.1 component checker, and isolated stock runtime fixtures. Two hit NPCs each queued nonempty 17-joint motor targets and returned from reacting to balancing. These are limited tests, not proof of convincing continuous stepping or retained aiming/firing.

The upright pelvis remains anchored. Wound clutching, crawling, fully physical get-up, broad skeleton/scale compatibility, and general combat quality remain incomplete or unverified. Only a compatible shared authored rig definition is supported per process. Windows and the user's actual Amethyst GUI deployment have not been verified. The headless Gamescope wrapper also crashed on teardown after successful inner game/verifier exits.

Publishing this repository does not change the gameplay component. See [the versioned mod documentation](mods/nvforever-delirium/README.md), [provenance](mods/nvforever-delirium/PROVENANCE.md), and [recorded validation](mods/nvforever-delirium/VALIDATION_0_8.json). Those documents describe the original local 0.8.0 delivery; their statements that no catalog was published refer to that earlier delivery.

## Build from source

Install a current Rust toolchain and the `wasm32-wasip2` target, then:

```sh
cd mods/nvforever-delirium
cargo test --locked
cargo build --locked --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/nvforever_delirium.wasm mod.wasm
/path/to/NVForever-0.10.1/fnvtool codemod check .
```

Registry dependencies require network access or a populated local Cargo cache. Path dependencies are vendored. No proprietary game meshes, animation clips, saves, or game-derived geometry fixtures are distributed.

## Attribution and license

The combined mod is **GPL-3.0-only**. Preserve the vendored upstream licenses and [third-party notices](mods/nvforever-delirium/THIRD_PARTY_NOTICES.txt).

- [YoucefNabil/delirium-physics](https://github.com/YoucefNabil/delirium-physics): actual Delirium behavior code, pinned provenance in the mod documentation.
- [YoucefNabil/skyrim-delirium](https://github.com/YoucefNabil/skyrim-delirium): authored-rig integration reference.
- [cyberquach/betterer-walk-and-run](https://github.com/cyberquach/betterer-walk-and-run): attributed support-reference smoothing adaptation; not full foot IK.
- [LootJunkieAzza/NVForever](https://github.com/LootJunkieAzza/NVForever): SDK/WIT and stock motor API.
- [LootJunkieAzza/NVForever-Codemods](https://github.com/LootJunkieAzza/NVForever-Codemods): package layout and catalog format reference. Its generator scripts are not redistributed here because their redistribution license was not established.

Not affiliated with Bethesda, Rockstar, NaturalMotion, or the upstream NVForever project. No SubPhoria implementation is redistributed.