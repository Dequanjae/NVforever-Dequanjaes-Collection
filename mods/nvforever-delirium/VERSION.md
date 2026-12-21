# Version 0.8.0 — stock v0.10.1 positional motors

Parent: complete immutable 0.7.0 snapshot. Application Hermes Agent / Naamah; model gpt-6.1-sol; reasoning mode runtime default. The previously interrupted 0.8 folder was only a parent copy before implementation resumed.

Changed: official v0.10.1 SDK, Agent motor-target extraction/tests, host stock feedback/motor commands and supported attachment-token channel, stock_feedback.rs and tests, stock route regression, normal mod-layer/home fixture modes, manifest/docs/provenance/validation. Raw custom dynamics imports and impulses are removed from the shipped host. Delirium code remains a production dependency. No new Delirium vendor patch was needed. The motor test uses independently authored synthetic geometry rather than copied game-derived values.

Observed: native tests, release component and stock checker; unmodified official engine runs with normal mod-layer and home/codemods discovery. Two actual hit actors each queue 17 motor targets and return to Balancing. Response/post-release frames inspected. Exact evidence/hash and mode limitations are in VALIDATION_0_8.json. Native game/verifier pass; headless compositor crashes only after child shutdown (139), so overall wrapper is not clean.

This is an approximate motor-servo coupling, not torque FOLLOW. Measured-inertia impulse-response guarantees and Delirium external-force transport do not carry over. No broad gait/combat/death/get-up/rig compatibility claim, no Windows runtime test, no live Amethyst/exporter repair or publication. Installed games/engines/user homes/profiles/saves remain untouched; tests use isolated homes.
