## Shader and audio performance update

- Selective SimplifyCFG and LICM backports from MiniVI PR #429 (Androtim/MiniVI, head dd6b2f0f659b329739930ef030a9dc1d15f36354).
- Asynchronous Opus workers from ReVIctory commit 71de60b24126155527217a0b11c0525196cd79f5.
- Both launchers enable these changes (shader optimizer mask 831, APU async 1) by default only for the measured RTX 3080 Series S 1080p DLSS Quality profile with FG off and FG-ready off. Other profiles keep optimizer mask 63 and synchronous Opus. The existing texture admission reserve, Page Buffers Mode 3 and memory-core options are retained.
- Original upstream attribution and GPL-3.0 source are included. The engine is the exact benchmarked binary (not recompiled or resource-edited for this release); version 0.2.15.13 is the launcher/release version.

### Measured results

Same copied save, 30-second scripted movement and rapid camera turns, compatible warm caches, 1080p output, DLSS Quality, FG off, RTX 3080. Order A/B/C/B/A; C uses the new shader optimizer with async Opus disabled.

| Arm | Individual presented FPS | Mean FPS | Mean presented P99 |
|---|---|---:|---:|
| A: 0.2.15.12 | 25.43, 25.42 | 25.425 | 83.5364 ms |
| B: new optimizer + async Opus | 25.64, 25.81 | 25.725 | 83.9741 ms |
| C: new optimizer, synchronous Opus | 25.32 | 25.32 | 82.8253 ms |

B's observed mean gain was 1.18%; maximum sampled present interval was 109.22 ms versus 188.47 ms for A. P99 was marginally worse (+0.52%). This is a limited five-run comparison, not proof of a statistically reliable gain or eliminated stutter; draw counts and views varied. All five measured routes had zero pending pipeline compilations and zero blocked texture-budget samples (29 total). No widespread new visual defects were seen in the reviewed screenshots, but complete image equivalence is not established. Existing unsupported draws remain. Stable 30 FPS has not been achieved.

Shader tests: 313 passed, 0 failed, 5 ignored both at the original default and mask 831. Opus isolated tests: 3 passed. Four launcher-plan checks passed, including FG-on fallback and preparation/play switch consistency. The new launchers were not used for a fresh gameplay benchmark; the exact candidate engine and equivalent tested profile switches were used in the five runs.

### Cache and installation

Keep your original installation, saves, settings and cache. This release changes the shader translator fingerprint: old cached translations cannot be treated as compatible. The existing launcher may invoke its normal preparation workflow when there is no valid receipt for the new engine/profile. Use a separate compatible prepared cache before gameplay or benchmarking; do not delete the old cache. This release does not distribute game data, personal files or caches. No automatic installation or gameplay run was performed on the test PC.

### Engine SHA-256

`AC44C900EEA5AFA84222822E5EB424FAFD28B5E42B25D665E4F458E542B2020C`