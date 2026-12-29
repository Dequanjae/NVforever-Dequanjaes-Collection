# NVforever — Dequanjae's Collection

Two NVForever 0.10.1 code mods in one repository:

| Folder | Mod | Mod ID | Version | What it does |
| --- | --- | --- | --- | --- |
| [`NVforever-Delirium/`](NVforever-Delirium) | FNForever Delirium | `nvforever-delirium` | 0.8.0 | Experimental Delirium-powered NPC physical hit reactions (stock NVForever 0.10.1) |
| [`NVforver-Movement/`](NVforver-Movement) | FNForever Movement | `nvforever-movement` | 0.4.0 | Quake-style movement, native jump/crouch/slide, procedural first-person poses |

Each folder is a complete, unmodified copy of its original repository (all tracked files, vendored SDK crates, manifests, licenses and validation records), combined into one commit with both original commits as parents so both histories are preserved.

## Installing

Install both mods through the NVForever launcher's **Code Mods → Add Source…** using this repository.

1. Add **`Dequanjae/NVforever-Dequanjaes-Collection`** and confirm the third-party source.
2. Select **NVForever Movement** and/or **Delirium Character Controller — Experimental**, review permissions, and install/enable.
3. If a previous manual `codemods/nvforever-movement` or `codemods/nvforever-delirium` folder exists, move it outside `codemods` first so the launcher owns the install. Do not enable duplicate installations.

The `v0.8.1` release contains both packages and one combined `codemods-index.json`. New installs use this repository. The old standalone repositories are no longer install sources; existing installations may still be pinned to their old source URLs and need to switch to this collection.

The mods are independent and do not depend on each other.

## Building from source

Build each mod from the repository root; paths and commands are unchanged from the originals.

```sh
# Delirium
cd NVforever-Delirium/mods/nvforever-delirium
cargo test --locked
cargo build --locked --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/nvforever_delirium.wasm mod.wasm
/path/to/NVForever-0.10.1/fnvtool codemod check .
```

```sh
# Movement (vendored deps, offline)
cd NVforver-Movement/mods/nvforever-movement
cargo test --offline --locked
cargo build --offline --locked --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/nvforever_movement.wasm mod.wasm
/path/to/fnvtool codemod check .
```

## Verification status

- Folder contents verified byte-for-byte identical to the source commits (`diff -r`, no differences).
- 182 files in `NVforever-Delirium`, 2962 files in `NVforver-Movement` (including vendored dependencies).
- No nested `.git` directories, no submodules, no symlinks used as mod entries.
- Combined catalog v0.8.1 is published and verified over HTTP: `repo` is the collection, both mods are listed with collection-owned download URLs, and downloaded package hashes/sizes match. Actual launcher Add Source installation still needs your test. The mods' own docs state their limits (experimental Delirium reactions; limited movement validation, no Windows testing, unverified on the user's Amethyst setup).

## License and attribution

Both mods are GPL-3.0-only. Keep each folder's `LICENSE`, `THIRD_PARTY_NOTICES` / `THIRD_PARTY_LICENSES`, and provenance documents intact. Not affiliated with Bethesda, Rockstar, NaturalMotion, or the upstream NVForever project.

## Repositories

- This repository — the canonical combined source. It is the converted `Dequanjae/FNForever-Delirium` repository, renamed to `NVforever-Dequanjaes-Collection`; the Delirium mod lives under `NVforever-Delirium/`. The old `FNForever-Delirium` URL redirects, but launcher origin validation may not follow redirects, so use this repository.
- [FNForever-Movement](https://github.com/Dequanjae/FNForever-Movement) — legacy standalone repository; the Movement mod lives under `NVforver-Movement/`. It is no longer an install source for new installs.
