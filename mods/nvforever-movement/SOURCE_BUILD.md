# Build the corresponding source

The separate source ZIP includes the pinned SDK and Cargo registry source, plus `.cargo/config.toml` selecting the vendored registry. Install Rust and its `wasm32-wasip2` target first. Extract the source ZIP and run from the directory containing Cargo.toml:

```sh
cargo test --locked --offline
cargo build --locked --offline --release --target wasm32-wasip2
```

Copy `target/wasm32-wasip2/release/nvforever_movement.wasm` to `mod.wasm`, then run the matching stock NVForever 0.10 authoring tool:

```sh
fnvtool codemod check .
fnvtool codemod package . --out nvforever-movement-0.3.0.zip
```

The authoring tool's package contains the manifest and component. Preserve this project's README, LICENSE, provenance and third-party license notices alongside them when redistributing. No game assets or installed engine executable are included. The runtime ZIP, not the source ZIP, is the archive to install with a mod manager.

`tools/engine_smoke.py --help` describes isolated runtime fixtures. It requires an actual graphical session, stock engine resources and executable, and your own game Data. The source ZIP does not include game Data. `--package` exercises normal Data-root code-mod discovery; without it the harness uses explicit developer loading. A synthetic gamepad fixture is not a physical-controller test.
