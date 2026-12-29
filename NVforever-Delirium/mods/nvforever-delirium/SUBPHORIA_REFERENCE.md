# SubPhoria reference inspection

Source: https://steamcommunity.com/sharedfiles/filedetails/?id=3848468541
Installed item: /mnt/Games/SteamLibrary/steamapps/workshop/content/590830/3848468541

## Observed

The installed package identifies itself as SubPhoria, API version 39, parent package facepunch.sandbox. It contains 49 readable .csx script files. Initial source inspection covered rgbalance.csx, rgaimpose.csx, rgwound.csx, rgrecovery.csx and rgcrawl.csx, plus symbol search in the entity directory. No scripts were executed or modified. No license/readme/copying filename was found in this installed item; that does not establish permission to copy or redistribute the implementation.

Useful architectural reference points, not copied implementation:

- rgbalance.csx: separates measurement of mass, velocity, body orientation and support from active standing control. It tracks support feet, balance error and a velocity-aware capture point. These are closer to the requested corrective stepping than a timed flinch.
- rgaimpose.csx: separates aim target, weapon placement/orientation, arm goals and physical execution. Its targets come from player/cursor/camera state; NVForever NPC combat targets need their own host bridge.
- rgwound.csx: tracks a wound relative to its moving body part and gives reaching only to available hands. Weapon ownership takes precedence, so guarding a wound must not steal an occupied weapon hand.
- rgrecovery.csx: defines staged physical recovery, including prone/side transitions, hand support, kneeling and rising before final animation handback. Presence of these source stages is not an observed runtime proof in either engine.
- rgcrawl.csx: coordinates hand reach/plant/pull and can move away from a blocked recovery area. Player input is part of its design; adapting this to NPCs requires an independently implemented AI intent and environmental-query path.

The Workshop page explicitly describes the published addon as player-focused, with NPC support planned. A commenter claims an NPC variant; that comment is not a verified compatible implementation or a license grant to this project.

## Integration boundary and status

Use this as a behavior/architecture reference for independently authored NVForever code. Do not copy its source, tuning or assets absent a verified applicable license or permission. s&box components are not NVForever hooks or drop-in Rust/WASI code. This source does not remove the need for physical-root/combat ownership, real collision queries, body/weapon mappings and per-NPC lifetimes in our host.

Current check found no src/original_controller.rs or tests/original_controller.rs in 0.4.0. There is still no new working original-ragdoll build or gameplay proof. The reference inspection is real progress in source research, not an implemented reaction system.
