# NVForever Movement 0.4.0

Standalone movement for **stock NVForever 0.10.1 / Code Mods API 0.4**. No Delirium component, engine fork, xNVSE DLL or ESP is required.

## Changes in 0.3.0 (gameplay lineage)

- Eight native Code Mods settings, applied while playing: ground friction, stop speed, ground acceleration, air acceleration, air projection limit, maximum speed, slide friction and slide duration.
- Original procedural mantle/vault, ledge/climb and slide poses on NVForever's native body skeleton. Mantle and slide have been rendered in first-person-body tests. This is not an imported Mirror's Edge animation set or an exact hand-contact solver.
- Anatomical calibration from the actual rest hierarchy; native animated-root redistribution is respected. Poses blend against the current native pose and leave camera, head, weapon and unrelated bones unclaimed.
- Stronger default acceleration. Friction changes alter actual movement, not just displayed settings. Raising maximum speed alone does not raise the native straight-running request.
- Existing native keyboard/gamepad Jump and Sneak controls retained. No dodge, double jump or wallrun.

## Install through the NVForever launcher

1. Open the launcher's **Code Mods → Add Source…**
2. Add **`Dequanjae/NVforever-Dequanjaes-Collection`** and confirm the third-party source.
3. Select **NVForever Movement**, review its permissions, install and enable it.
4. If a previous manual `codemods/nvforever-movement` folder exists, move it outside `codemods` first so the launcher owns the installation. Do not enable duplicate versions.

The standalone `FNForever-Movement` repository still exists for existing installs but is not an install source for new installs; the launcher should use the collection.

## Install with Amethyst or Mod Organizer 2 (manual/manager)

1. Disable the older NVForever Movement version to avoid duplicate IDs. The runtime ZIP is flat (`codemod.toml`, `mod.wasm`, `README.md`, `LICENSE`, `config.toml`); for a Data-root manager create `NVForever/CodeMods/nvforever-movement/` and copy the ZIP contents into that folder. Do not double-wrap.
2. Enable the mod in your manager and launch **NVForever**, not FalloutNV.exe or xNVSE, through that profile/deployment.
3. Open **Settings > Code Mods**, enable **NVForever Movement**, and accept its permissions. Copying the archive does not itself authorize it.
4. Enable **Settings > Gameplay > Camera > first-person-body** for visible native-body poses (the tested native layout). **Holster your weapon** for mantle arms: the stock renderer hides body arms while weapon/Pip-Boy arms are shown. This mod does not control the separate weapon viewmodel.
5. Enable **Settings > Gameplay > Game > sneak-bounding-box** for the actual crouch capsule. Camera lowering alone does not provide clearance. The mod does not overwrite your engine INI.

Actual manager GUI installation and physical gamepad hardware were not tested. Normal extracted-package discovery is tested separately in disposable homes.

## Native tuning

Open **Settings > Code Mods > NVForever Movement** and edit its float entries. Stock NVForever uses numeric editors, **not draggable sliders**. Changes save through the engine and reach the active movement instance without restarting.

Defaults: `ground_friction=6`, `stop_speed=100`, `ground_acceleration=18`, `air_acceleration=8`, `air_speed_limit=90`, `max_speed=520`, `slide_friction=1.2`, `slide_duration=1.1`.

To make friction easy to compare, try ground friction **2** versus **12** on the same open ground. Lower values retain momentum longer. The native menu was exercised changing friction from 6 to 2; both gameplay and movement logs received 2. Native helper tests exercise the effect of all eight fields. Every setting is bounded and nonfinite input falls back safely.

## Controls

Use your existing NVForever **Move**, **Look**, **Jump**, and **Sneak/Crouch** bindings. Follow native remaps rather than assuming Xbox A/B: the inspected stock layout uses Y for Jump and LS for Sneak.

- Press Jump toward a reachable obstacle to vault/grab.
- Release Jump, then press it again to climb a held ledge. Holding Jump never auto-climbs.
- Sneak drops from a ledge; hanging is limited to three seconds.
- Move fast and enter Sneak to slide. Native crouch follows the engine's toggle/hold setting.
- Console diagnostics: `VM_Status`, `VM_Disable`, `VM_Enable`. No console activation is required after normal enable/permission acceptance.

## Evidence and limitations

See `VALIDATION.md` and `VALIDATION.json` for actual checks and fixture paths. Native helper checks, component validation, package discovery, in-game settings changes and rendered observations are separate evidence.

This remains a test build. First-person mantle hands and slide body motion are visible in selected unarmed Goodsprings fixtures; hand placement is procedural, not exact ledge contact. Stills do not establish polished continuous animation. Native weapon-arm integration, moving surfaces, low-ceiling slides, every weapon/terrain combination, water suspension, physical controller hardware, manager GUI installation and long play sessions are not validated. Stock engine soft motion-budget warnings occurred; there is no all-frames-under-budget claim.

Do not combine with another player-movement owner or parkour/gravity controller. Native collision/gravity remain authoritative outside explicitly swept traversal. Test with a disposable session and keep save backups.

## Source and license

GPL-3.0-only; corresponding source is supplied separately, including the pinned SDK and vendored registry sources. Dependency licenses remain their own. See `PROVENANCE.md`, `LICENSE` and `THIRD_PARTY_NOTICES.md`. No original game or Mirror's Edge assets are included.

- https://github.com/LootJunkieAzza/NVForever
- https://wiki.nv-forever.com/code-mods/installing-and-enabling
- https://wiki.nv-forever.com/mods/mod-organizer-2
- https://github.com/ChrisDKN/Amethyst-Mod-Manager/releases