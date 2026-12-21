# VI <- VODKA migration provenance

## Upstream target override — 2026-12-21

The user explicitly selected the newest available VODKA revision. The current upstream target is **v0.9.0-rc.1**, commit `a9189406079d42f53ef37981b7666cd488f23504`, tagged 2026-12-20. It is a Release Candidate, not a stable release. The official `main` branch still points to stable `v0.8.1` (`da4549a766325faecbd58d7c0b830b1614d2b44b`). The migration therefore uses the v0.8.1 baseline plus a selectively reviewed v0.9.0-rc.1 delta. No wholesale merge or source replacement is allowed.

## Verified ports

### `de80681` — reject overflowing kept-mip MiB overrides

- Upstream: VODKA commit `de806819e0742f5911e0b820c491f7cb4fc2f679`, included in `v0.9.0-rc.1`.
- VI target: `engine/crates/larp-gpu/src/mips.rs`, `kept_cap()`.
- Adaptation: parse `LARP_KEPT_MIPS_MB` through `parse_kept_cap()` and use `checked_mul(1 << 20)` instead of `checked_shl(20)`. Rust's checked shift validates the shift amount, not loss of high value bits; checked multiplication rejects MiB values that cannot be represented in bytes. Invalid/overflowing values fall back to the automatic limit (`None`).
- Kept `kept_cap()` private because VI has no external caller requiring the visibility expansion in upstream.
- Regression test: `mips::kept_limit_tests::overflowing_mib_caps_use_auto_instead_of_wrapping_to_small_limits`.
- Verification: `cargo test --release --offline --locked -p larp-gpu --lib overflowing_mib_caps_use_auto_instead_of_wrapping_to_small_limits -- --test-threads=1` — PASS, 1 passed, 0 failed, exit 0.
- `git -c core.whitespace=cr-at-eol diff --check` — PASS, exit 0.
- Backup before edit: `C:\AI-Workspace\VI-VODKA-Migration\backups\mips.rs.before-v090rc-keptcap.20261221-0215.bak` (SHA-256 matched source before edit).

## Existing verified work retained

- `d349171` warm-manifest identity sub-port in `engine/crates/larp-gpu/src/pipeline/manifest.rs`; see `../../reports/D349171-MANIFEST-IDENTITY-PORT-RESULT.md`.
- `19c68e6`-derived lazy retained-mip iterator in `engine/crates/larp-gpu/src/mips.rs`; see `../../reports/checkpoint-81-retained-levels-port.md`.
- Existing dirty `engine/Cargo.lock`, build logs, reports, and `cardmem.rs` backup are preserved; none were cleaned or reset.

## Scope and safety

Only exact, compatible features are ported. VODKA v0.9.0-rc.1 changes roughly 42,307 insertions and 3,301 deletions across 100 GPU/HLE files compared with v0.8.1; direct wholesale replacement is unsafe for VI's custom queue, card-memory API, texture residency, DualSense, trainer, frame-generation and launcher behavior. No game/engine launch, GPU runtime test, deployment, G: access, push, or release was performed.

## Current next action

The sparse-range candidate (`7c5a5b3`) described below has since been ported and CPU-tested. Continue the source-level audit of the remaining v0.9.0-rc.1 texture-residency, streaming, queue, frame-pacing and frame-generation changes. Review `6c9ab45` and `8b30b14` individually against VI call sites before adapting; do not merge the RC wholesale. See `../../reports/checkpoint-88-native-controller-and-workspace-check.md` for the latest verified state.


### `7c5a5b3` — saturate sparse-buffer range arithmetic

- Upstream: VODKA commit `7c5a5b35e188a98c3162d4405847c7774a359ca2`, included in `v0.9.0-rc.1`.
- VI target: `engine/crates/larp-gpu/src/sparse.rs`, `Sparse::new()` and `Sparse::span()`.
- Call-site mapping: VI's sparse module is used by geometry pieces and RT position/structure pools. `Sparse` fields are private; the width invariant is established in `Sparse::new()` and consumed by `span()`. No VODKA-only call site or struct/API was copied.
- Adaptation: added checked `round_up_to_chunk()` and saturating/clamped `span_chunks()`. `Sparse::new()` now rejects width rounding overflow; `Sparse::span()` no longer wraps `at + len` and retains zero-length one-byte semantics.
- Regression tests: three tests cover rounded widths, zero-length/boundary spans, and end overflow.
- Verification: `cargo test --release --offline --locked -p larp-gpu --lib span_tests -- --test-threads=1` — PASS, 4 tests matched (3 new sparse tests plus existing `host::copy_span_tests`), 0 failed, exit 0.
- `git -c core.whitespace=cr-at-eol diff --check` — PASS, exit 0.
- Backup: `C:\AI-Workspace\VI-VODKA-Migration\backups\sparse.rs.before-v090rc-saturating-ranges.20261221-0225.bak`; pre-edit source and backup SHA-256 `FF25BF49A4C9AE2B6AA10466988A6D40F7671DFC51735EDFE41D294F4BA72BA1`.
- Post-edit `sparse.rs` SHA-256: `1EF397B65B82618CEC7E4DD8A9C19DD3F4A86731DFD0F66AC7321A394697C986`.


### `43ba8a2` — bounded DirectStorage retries (VI-adapted sub-port)

- Upstream: VODKA commit `43ba8a2f0976e87e393713fe2404627f969f5299`, included in `v0.9.0-rc.1`.
- VI target: `engine/crates/larp-hle/src/modules/dstorage.rs`, `read_from()` and its file-backed `seek_read` loop.
- VI already has a disk-backed decoded-result store (`store.rs`) and no equivalent of upstream `inflate_cache::release_decoded()`. The cache-release step was therefore deliberately not fabricated or copied. This is a **bounded retry/backoff sub-port**, not a byte-for-byte port of the upstream cache-reclaim behavior.
- Added the upstream transient Windows resource-error classification (8, 14, 1450–1453, 1455), one-time warning, and bounded waits `[2, 5, 10, 20, 50, 100, 300, 1000]` ms. Non-transient errors still fail immediately; partial-prefix accounting and reader-handle return to the per-file pool are preserved.
- Added injectable `read_exact_with()` and 3 CPU-only tests for recovery, finite retry exhaustion, and non-transient/partial-prefix behavior.
- Verification: `cargo test --release --offline --locked -p larp-hle --lib read_retry_tests -- --test-threads=1` — PASS, 3 passed, 0 failed, exit 0.
- `git -c core.whitespace=cr-at-eol diff --check` — PASS, exit 0.
- Backup: `C:\AI-Workspace\VI-VODKA-Migration\backups\dstorage.rs.before-v090rc-bounded-retries.20261221-0240.bak`; pre-edit source and backup SHA-256 `F08AC98EBB55A69A3C6FC9FD39E76C6DB70F82F7EA199EEC7C18F20A5D12F8DF`.
- Post-edit `dstorage.rs` SHA-256: `81F210E3E2F5CA72A7DFE5C64A9B1CBF57011F3D6E9F9650BCC788E3AC1FC618`.


### `de38e0d` — prevent u32 wrap in rectangle vertex bounds

- Upstream: VODKA commit `de38e0d845df46f1dde07859df45bb718d6681d4`, included in `v0.9.0-rc.1`.
- VI target: `engine/crates/larp-gpu/src/draw.rs`, `State::rectangles()`.
- VI had the same vulnerable `first + count` expression in the vertex-buffer bounds check. Added `vertices_fit()` to widen the sum to u64 and use checked multiplication before comparing against the buffer size.
- Added regression test `draw::tests::rectangles_refuse_a_vertex_range_whose_u32_sum_wraps` for wraparound, valid ranges, exact bounds and multiplication overflow.
- Verification: `cargo test --release --offline --locked -p larp-gpu --lib rectangles_refuse_a_vertex_range_whose_u32_sum_wraps -- --test-threads=1` — PASS, 1 passed, 0 failed, exit 0.
- `git -c core.whitespace=cr-at-eol diff --check` — PASS, exit 0.
- Backup: `C:\AI-Workspace\VI-VODKA-Migration\backups\draw.rs.before-v090rc-rect-range-u64.20261221-0250.bak`; pre-edit source and backup SHA-256 `C9974CAFBFCAD46775D1BA36106C328D99B7A1594378AB7AC8F799BF3020333A`.
- Post-edit `draw.rs` SHA-256: `A721F11DA08EA2E73CA0B89C05596ACF62162B8172CF52C6941EADE6B66CF3FB`.


## Combined CPU regression gate — 2026-12-21

- `cargo test --release --offline --locked -p larp-gpu --lib -- --skip real_d3d12 --skip readback_write_ranges_on_hardware --test-threads=1` — PASS: 500 passed, 0 failed, 14 ignored, 8 hardware tests filtered, exit 0. Includes the retained-mip, kept-cap, sparse-range and rectangle-range changes.
- `cargo test --release --offline --locked -p larp-hle --lib -- --test-threads=1` — PASS: 179 passed, 0 failed, 6 ignored, exit 0. Includes the DirectStorage retry/backoff tests.
- These are CPU/unit regression gates only. No D3D12 hardware tests, game/engine launch, GPU runtime validation, deployment, or launcher smoke test was performed.


## Non-test compile and final worktree checks — 2026-12-21

- `cargo check --release --offline --locked -p larp-gpu -p larp-hle` — PASS, exit 0.
- Final `git -c core.whitespace=cr-at-eol diff --check` — PASS, exit 0.
- `cargo fmt --all -- --check` — FAIL, exit 1. It reports extensive formatting differences across the existing workspace, including untouched files. No global rustfmt was run because that would rewrite large unrelated portions of VI. This formatting gate remains open; compilation and tests pass.
- Final modified source hashes and worktree status are recorded in `../../reports/checkpoint-87-v090rc-final-regression.md`.


### 3661ad3 — support explicit Native DualSense input beside SDL PlayStation pads

- Upstream: VODKA commit `3661ad38c8a85b06333053e03bc8b297957785f3`.
- VI targets: `engine/crates/larp-hle/src/modules/gameinput/playstation.rs` and `gameinput.rs`.
- VI's `LARP_DUALSENSE` parser previously recognized Off / Auto / Both only; `native` fell through to Auto. Added `Mode::Native` and trimmed, case-insensitive parsing.
- Added a pure HID-selection policy: Off never samples; Auto/Both retain the SDL PlayStation exclusion; Native samples HID even when SDL lists a PlayStation controller.
- In Native mode, a reporting HID pad is preferred and SDL is retained as fallback until HID produces a usable report. Other modes preserve their previous merge behavior.
- This is a VI-native adaptation; upstream's larger AutoHid routing model was not copied.
- Focused policy test passed 1/1; full larp-hle release suite passed 180/180 (6 ignored); existing environment parser test passed 1/1.
- Full workspace `cargo check --release --offline --locked --workspace` passed after setting Windows SDK `rc.exe` and include paths in the shell. `git diff --check` passed.
- Backups and hashes: see `../../reports/checkpoint-88-native-controller-and-workspace-check.md`.
