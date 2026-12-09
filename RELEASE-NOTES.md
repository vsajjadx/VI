# Vi 1.2.6.4 - Performance and guarded Async Compute

Vi is a modified Larp-derived engine. Original authors, copyright, licenses and notices are retained in the corresponding source and runtime. See the [previous release](https://github.com/vsajjadx/VI/releases/tag/v1.2.6.3) for the validated mouse wheel and historical visual fixes.

## Engine improvements
- Preserve the four DirectStorage priority classes, including real-time.
- Deduplicate successful open-buffer uploads within a submission.
- Reserve placement budget atomically; avoid over-reservation under contention.
- Pool independent archive read handles on confirmed SSDs; retain the original path for rotating or unknown storage.
- Cache exact heap span metadata and avoid unchanged-slot churn without omitting refreshes.
- Correct descriptor reference lifetime before slots are returned for reuse.
- Apply non-forcing WDDM residency hints to hot committed render targets and alias heaps containing them.
- Cache immutable texture layout metadata, with a bounded full-descriptor key.
- Drain decoded cache write queues after startup failure.
- Schedule independent graphics variants to reduce simultaneous first-use shader compilation.

## Optional Async Compute
The launcher now actually forwards Recording threads (5-8), and exposes Host compute queue, Compute wait optimization, and GPU pass profiling. The original 8-recorder default remains unchanged. Async Compute is experimental and requires five recorders; the original title context tables do not support eight recorders with async enabled. In Settings, choose Recording threads = 5, Asynchronous compute = on, Host compute queue = Compute (experimental), and Compute wait optimization = On (optimized). Restart is required. The compute-list verification gate is mandatory in that mode. Direct is the comparison/fallback. Set Recording threads back to Default and Host compute queue to Direct to restore the earlier scheduling path. GPU pass profiling is off by default; turn it off for ordinary performance measurements.

The ungated compute experiment crashed in the NVIDIA driver while recording a compute descriptor table. The guarded version subsequently passed that point and ran gameplay. This release uses the guarded configuration logic; the new wait option also preserves real dependencies. No graphics-only command is deliberately dropped to improve FPS.

## Runtime verification
The exact engine and launcher binaries were built offline. The final regression run passed 26 targeted native tests (one hardware sampler test ignored) and 27 launcher harness checks. A separate D3D12 residency hardware test passed earlier on the test PC. These are targeted checks, not a full test matrix.

On an RTX 3080 10 GB at 1080p with DLSS Native and FSR 2x configured, the previous guarded run exited normally. The new optimized run prepared all 107,596 recorded startup pipelines with zero failures, pending work or new compilation. Sampled queue/context guards remained zero. The owner accepted this candidate for release.

Measured per-frame report windows (not a paired benchmark):

| Counter | Guarded, waits off | Guarded, waits on |
|---|---:|---:|
| Total cross-queue waits | 112.65 | 83.60 |
| Layer-made waits (send, unknown dependency, split) | 37.19 | 7.16 |
| Direct copy-back lists | 15.00 | 0.00 |
| Compute copy-back lists | 0.00 | 15.00 |

These are counter reductions, not an FPS percentage gain. The sampled gameplay windows had variable workload; no controlled FPS improvement, universal stability, cross-GPU certification, or long-term image-quality matrix is claimed. The approved 156 shader replacement assets, previous shadow and exposure-aware FG fixes, wheel logic, and existing dependencies are retained. The source translator was not changed in this update.

## Source and credits
Adaptations are credited in the individual commits: LARP (DirectStorage priority, submission upload deduplication, heap snapshots, residency and pipeline scheduling); [MiniXS](https://github.com/Androtim/MiniXS) (independent SSD reads and cache failure handling); [larp-amd](https://github.com/iceboerg00/larp-amd) (atomic placement and descriptor lifetime); [OceanDrive](https://oceanport.site/SpaYco/OceanDrive) (bounded immutable layout-cache design). Original source and third-party notices remain applicable. Source archive and exact build identities accompany the runtime.

## Installation
Close the application normally before replacing runtime files. Extract the complete Windows NVIDIA Offline FULL ZIP and copy the VI directory contents as described in INSTALL.md. Preserve game files, personal saves, settings and compatible caches. No game files, personal configuration, compiled personal cache or machine-specific installer is included. Compatible Windows, .NET Framework and graphics driver are host prerequisites. The native startup gate is retained; a fresh installation may require offline preparation.

Distribution version: 1.2.6.4. Component versions remain 0.1.0 (engine) and 1.2.6.3 (launchers) to ship the exact tested binaries. SHA256SUMS.txt and runtime-verification.json identify the packaged artifacts.
