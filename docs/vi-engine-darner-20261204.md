# Darner backport candidate for VI v0.2.15.1

Base: VI v0.2.15.1, af11d10da1f228ef2e64300e2700e90515e5fabe. This patch targets the corresponding VI-Engine-Source.zip, not the differently structured crates/vi-* tree. Donor: tyr0nsur/Darner e3dc83a1d3b8fd16de2302d496d4cb11b25bc38f (GPL-3.0).

- Descriptor record boundaries: Darner 7a2c516 and 29c3404 (foxhound #504), including two regression tests; adapted the Windows memory API imports to the release engine.
- Shader compiler source directory: Darner a1c3ea3; resolve CARGO_MANIFEST_DIR when the build script executes.
- Pipeline library diagnostics: Darner f317584; suppress expected duplicate-name refusals, rate-limit other driver refusal logs.

Extract the original release's VI-Engine-Source.zip into a clean directory, then run `git apply --check <path-to-this-repository>/docs/vi-engine-darner-20261204.patch.txt` followed by `git apply <path-to-this-repository>/docs/vi-engine-darner-20261204.patch.txt` in the extracted root. Build with the original Rust toolchain, Windows x64 MSVC, Alder Lake target and the appropriate DXC. Run `cargo test --locked --release -p victory-gpu --target x86_64-pc-windows-msvc dirty_ -- --nocapture --test-threads=1`.

The patch was applied to a second extraction and the three source files matched the working tree after newline normalization. The launcher direct-PLAY backport is independently validated. This is a selective candidate, not an assertion that every Darner feature is compatible or that runtime FPS has improved. The existing texture-pool switches are preserved. Cache migration, Reflex and other features with materially different engine plumbing are not included. Do not remove saves or existing caches when testing.

## Validation on Windows x64

- Release cargo check: passed.
- Filtered victory-gpu Rust tests: 3 passed, 0 failed, including both new descriptor regressions (no hardware skip reported).
- Direct/Settings launcher fixture: saved and stale settings produce identical preload and play invocations.
- Real direct launcher smoke with the original v0.2.15.1 engine: engine started, rendered frames, did not open settings, and used a separate copy of the save data. No FPS benchmark claimed.

- Full offline locked release build (Rust 1.98.1, target-cpu=alderlake, no PGO profile): passed.
- Packaged engine CLI and a real warm-cache game start: passed; rendered frames and used copied save data. This smoke used the launcher's saved PlayArgs and StartInfo with a staged engine, not a new complete preload. No controlled FPS comparison yet.
- Local installation: backed up original engine and launchers; verified installed hashes.
