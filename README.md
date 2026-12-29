# NVforever — Dequanjae's Collection

Two NVForever 0.10.1 code mods in one repository:

| Folder | Mod | Mod ID | Version | What it does |
| --- | --- | --- | --- | --- |
| [`NVforever-Delirium/`](NVforever-Delirium) | FNForever Delirium | `nvforever-delirium` | 0.8.0 | Experimental Delirium-powered NPC physical hit reactions (stock NVForever 0.10.1) |
| [`NVforver-Movement/`](NVforver-Movement) | FNForever Movement | `nvforever-movement` | 0.4.0 | Quake-style movement, native jump/crouch/slide, procedural first-person poses |

Each folder is a complete, unmodified copy of its original repository (all tracked files, vendored SDK crates, manifests, licenses and validation records), combined into one commit with both original commits as parents so both histories are preserved.

## Installing

Both mods install through the NVForever launcher's **Code Mods → Add Source…**.

- **Movement:** add `Dequanjae/FNForever-Movement`; it remains an independent source at its original repository.
- **Delirium:** this repository is the converted `Dequanjae/FNForever-Delirium` repository; its new name is `NVforever-Dequanjaes-Collection`. It has not been published as a combined launcher catalog yet: Add Source expects a repo root containing `mods/<mod-id>/` plus a release-built `codemods-index.json`, while this layout nests each mod under its own folder. A release process could stage the two nested mod directories into a temporary root `mods/` tree and build a combined index without changing this repository layout.

Enable either or both; they are independent and do not depend on each other. Do not enable duplicate installations — if a previous manual `codemods/nvforever-delirium` or `codemods/nvforever-movement` folder exists, move it outside `codemods` first so the launcher owns the install.

**Important:** this collection is a source archive, not yet a verified single Add Source. Renaming the Delirium repository redirects its public URL, but launcher origin validation, embedded asset URLs, and catalog source identifiers may not follow the redirect; verify with an actual install after publishing. The Delirium and Movement releases remain on their repositories, but this collection has not published a combined `codemods-index.json`.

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
- Launcher catalog/install behavior not tested here; the mods' own docs state their limits (experimental Delirium reactions; limited movement validation, no Windows testing, unverified on the user's Amethyst setup).

## License and attribution

Both mods are GPL-3.0-only. Keep each folder's `LICENSE`, `THIRD_PARTY_NOTICES` / `THIRD_PARTY_LICENSES`, and provenance documents intact. Not affiliated with Bethesda, Rockstar, NaturalMotion, or the upstream NVForever project.

## Repositories

- This repository — the converted `Dequanjae/FNForever-Delirium` repository, renamed to `NVforever-Dequanjaes-Collection`; the Delirium mod lives under `NVforever-Delirium/`. The old `FNForever-Delirium` name has been replaced by this repository.
- [FNForever-Movement](https://github.com/Dequanjae/FNForever-Movement) — independent source, untouched; the Movement mod lives under `NVforver-Movement/`.
