# Source and licensing provenance — 0.8.0

Combined mod: GPL-3.0-only. Existing upstream licenses/notices remain intact.

## Actual runtime library

https://github.com/YoucefNabil/delirium-physics branch skyrim, revision ba10b90a1d32d0512518662deb1203e26daa4e10. `git ls-remote` reconfirmed that revision. The existing vendor tree has the recorded WASI portability patch for an unused native reader (explicit Unsupported, not fabricated data). Its Agent/full Character/FOLLOW behavior is back in the production dependency/callback path. The original 0.5 controller remains only as historical source/regression coverage, not the selected host controller.

Authored New Vegas rig geometry, interpolation, tuning and retargeting are approximate. No GTA IV character files, game-derived exports or tuning tables are bundled or loaded by this adapter.

## Skyrim adapter reference

https://github.com/YoucefNabil/skyrim-delirium at 1921f73700c228407ee6e9c7ed619299aad8d084, GPL-3.0. Source inspected: plugin/src/core/engine.cpp lines 89–106 supports mod-owned-character initialization when GTA input is absent; body/takeover.cpp provides incoming/zero poses; body/drive.cpp follows the pelvis and heading. These are integration references, not transplanted SKSE/Havok hooks. The NVForever upright capsule/combat contract still differs and was not silently bypassed.

## Betterer adaptation

https://github.com/cyberquach/betterer-walk-and-run . The exact main ref reported by git ls-remote is 741ac8603e7f3770f788baece5b8772abb3b465f904c7b5ad36e8a69cc1df317 (preserved verbatim). Copyright (C) 2026 cyberquach; GPL-3.0-or-later. src/ground_reference.rs is a modified Rust adaptation of src/core/ground.cc's support-combination/asymmetric-smoothing method, with measured-contact geometry rather than Skyrim rays. Its source retains attribution, modification and warranty/license notices. retarget.cc informed coherent reference placement; no full IK implementation is claimed. No ARDY weights, ONNX/DirectML libraries or text encoders are included.

## NVForever and game assets

Official stock SDK/runtime target: https://github.com/LootJunkieAzza/NVForever at v0.10.1 commit9380034384a0e8ba3191b77e655a24ff7ac1f167. SDK is MIT OR Apache-2.0, host GPL-3.0-or-later. The official Linux release archive matched published SHA256SUMS; no engine source was modified. Custom physical-rig-dynamics is no longer imported. The previous engine fork is historical rollback only.

Owner's Fallout New Vegas data and get-up clips are read at runtime, not redistributed. No Skyrim, SubPhoria or NV Compatibility Skeleton assets/code are bundled. Source and runtime validation grades remain separate; see README.md and VALIDATION_0_8.json. The source archive includes the mod and vendored path dependencies, not an independently validated offline Cargo registry mirror or custom engine executable.

## Multi-NPC adaptation

0.7.0 removes only the adapter's one-live-Agent guard. Delirium's immutable rig definition tables remain shared under a mutex; mutable Agent/Character/ragdoll/behavior state remains instance-owned. Incompatible rigs are rejected, not silently substituted. No new vendor change was required. Discovery uses inspected NVForever spatial_query::actors_in_radius, refs/actors/forms eligibility queries and gameplay Tick events. A relative 1e-5 mass compatibility bound handles observed inverse-mass round-trip noise without accepting a 1% mass difference.

## Motor-servo adaptation and packaging

0.8.0 derives native positional targets from actual Character::pose desired angles, inverts the authored bind/facing mapping and caps relative pose error. It does not convert raw Delirium torque to a motor angle or emit its external-force outputs. The original exact-inertia coupling's guarantees do not apply. Bone velocities are finite differences of bone poses; stock COM velocities are not relabeled as bone velocities. Upstream libraries, authored model geometry and the previous WASI portability patch remain attributed. Motor tests use synthetic authored geometry, not bundled game captures.

Native ZIP packaging uses the unmodified local package function from https://github.com/LootJunkieAzza/NVForever-Codemods at e0b8c4d12d29be2efb5ee19fa79d7edb8d7cbdb2. This is local packaging, not publication or a registered catalog source. Dependency notices are retained as LICENSE.md in that root-manifest ZIP and THIRD_PARTY_NOTICES.txt in the Data-root/source variants.
