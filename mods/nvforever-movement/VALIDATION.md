# Validation — NVForever Movement 0.3.0

## Exact final component

Stock installed NVForever 0.10.0 and Code Mods API 0.4 were used, not the Delirium engine fork. `VALIDATION.json` records the component hash. Normal-package fixtures extracted the manager ZIP into an owned mod layer, used `--mod-layer` without developer `--codemod`, and accepted permissions only in a disposable NVFOREVER_HOME. The extracted component and config schema were compared byte-for-byte with this source snapshot.

- `cargo fmt --check`: passed.
- `cargo test --locked --offline`: 19 controller, 1 settings and 11 animation tests passed (31 total).
- Release `wasm32-wasip2` build: passed.
- Installed stock `fnvtool codemod check` and `package`: passed; config schema is included.
- `artifacts/0.3-package-vault`: native pad Jump started a real swept vault and landed on the dumpster; actual host displacement and explicit disable were required. Native first-person forearms/hands are visible at the bottom edges of the inspected during frame. Exact hand contact is not established.
- `artifacts/0.3-package-slide`: native analog movement and Sneak triggered slide, time-varying body joint output and return toward native pose. Inspected frames show a native extended leg/foot. Stills are not proof of polished continuous motion.
- `artifacts/0.3-package-settings-retry`: actual native Settings > Code Mods numeric edit changed ground friction from 6 to 2; screenshot, gameplay config callback, motion application and resumed movement all corroborate it. This is a numeric editor, not a draggable slider.

All three final fixtures exited zero, produced screenshots, and reported no missing markers or verifier errors. Their logs were additionally checked against exact native trap/restart messages. Selected frame inspection and source/helper tests support the claims above; no broader visual quality claim is made.

## Earlier response comparisons

Earlier 0.3 fixtures `0.3-friction-2` and `0.3-friction-12` changed only friction on the same open-ground route and produced different actual resting positions. Animation fixes afterward did not change controller/settings code. Native tests independently measure friction 2 versus 12 stopping travel, acceleration/air response and the effect of all eight fields. Straight running still follows the native requested speed; a higher maximum alone does not create faster native input.

`03-baseline-comparison.json` records the earlier native-versus-0.2 stopping comparison separately. Older 0.2 vault, ledge climb/drop and manager fixtures remain historical evidence in the preserved rollback, not reruns of this final component. Ledge/climb controller regressions pass here; their updated body-animation quality has not received the same final in-game inspection as mantle and slide.

## Diagnosed failures and safeguards

- Bind/model axes were not the documented actor body axes. Anatomical basis now comes from global rest anatomy, with a rotated-rig regression.
- The actual native idle distributes the root rotation differently from the NIF bind: resolving unclaimed parents from bind transforms turned the authored pose incorrectly. Current native locals now resolve those parents. A synthetic root-to-hip redistribution test protects this without distributing extracted game data.
- Temporary skeleton/pose dumps used to diagnose that issue are removed from production callbacks and are not included in either archive.
- First final-package settings attempt `0.3-package-settings` was not a pass: its launcher exceeded 90 seconds; the log records slow rendering, a WASM interrupt and a host motion restart. A fresh retry completed normally with live edit and no trap/restart. Cause of that slow attempt is not conclusively established. The harness now rejects the engine's exact `motion tier stopped:` and `motion tier started again` messages; the failed log is rejected and the three final logs pass that predicate.
- Motion-budget soft warnings occurred in development/final runs. The successful settings retry averaged 129 microseconds per motion frame with peak 3811 microseconds. This is one observed fixture, not a performance guarantee.

## Remaining limits

The native renderer hides body arms while a weapon/Pip-Boy viewmodel is shown; holster for body-arm mantle visuals. This mod does not control the separate first-person weapon skeleton. Poses are original procedural animation, not an imported Mirror's Edge set or an exact ledge-contact solver.

Only selected Goodsprings terrain and synthetic native pad routing were exercised. Physical controller hardware, manager GUI installation, all weapons, low ceilings, moving supports, swimming and long sessions remain untested. Crouch collision clearance needs the engine's native `sneak-bounding-box` setting; the mod does not edit your engine settings to force it.

Normal profiles, saves, installed engine, original game Data and Delirium were not modified. Fixture homes and extractions remain inside the owned artifacts directory. No report uploads or repository publication were performed.
