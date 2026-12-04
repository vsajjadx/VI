# VI v0.2.15.2 — Darner backport, tested Alder Lake DX12

This is a stable update for the v0.2.15.1 Alder Lake DX12 release line; it does not supersede unrelated newer release lines. It retains the exact Darner-backport engine already built and tested (no post-benchmark engine rebuild).

- Direct GTA-VI.exe and the PLAY button share the normalized launcher path, including settings and preparation.
- Descriptor records spanning watch pages are mirrored correctly (Darner 7a2c516, 29c3404; foxhound #504).
- Shader build-script source-directory detection and pipeline-library failure diagnostics are backported (a1c3ea3, f317584).

## A/B results — 2026-12-04

Hardware: Intel Core i7-12700K, RTX 3080. DX12, Series S, 720p internal / DLSS Quality / 1080p output, frame generation and standby off. Both engines used the same installed executable path, existing warmed shader and driver caches, identical input scripts, and independent copies of the same save seed. PresentMon measured the principal DXGI swapchain. The 82,596,664-byte host-pipeline library had the same SHA-256 before and after the valid runs. No pipeline compilation was pending at the start of the scored samples.

| Workload | v0.2.15.1 FPS (two runs) | Darner FPS (two runs) |
| --- | --- | --- |
| Light movement, 13-second samples | 23.42, 23.36 | 23.36, 23.59 |
| Heavy movement/camera, 30-second samples | 21.72, 21.77 | 21.71, 21.77 |

Heavy route: eight movement segments, twelve rapid horizontal camera-turn inputs and four vertical camera inputs; before/after screenshots confirmed changes in character position/pose and camera viewpoint. All four valid runs stayed in gameplay with zero pending pipelines in the sampled route statistics.

| Heavy-route metric | v0.2.15.1 | Darner |
| --- | --- | --- |
| Mean presented FPS | 21.745 | 21.740 |
| Mean per-run presented P99 (ms) | 91.2938 | 92.86955 |
| Mean per-run displayed P99 (ms) | 90.7327 | 87.8458 |
| Presented intervals >100 ms (sum) | 5 | 5 |
| Displayed intervals >100 ms (sum) | 6 | 4 |

An unsuccessful launch PID verification was excluded and the missing Darner run repeated. The valid heavy-run order was A/B/A/B. The performance is effectively tied on this sample; this release is selected for retaining the functional fixes and slightly better observed displayed-tail statistics, not a proven FPS uplift. No full-game compatibility or frame-perfect visual-equivalence claim is made. Benchmark screenshots and title data remain local; they are not included in the repository or release.

## Validation and packaging

The prior full locked Rust 1.98.1 release build targeted Alder Lake without PGO. The selected engine passed the three filtered Rust tests and a real warm-cache game start; the four light and four heavy samples completed. Direct-play parity tests were repeated on the actual archived launcher executables with stale and current settings and passed. The corresponding engine source ZIP is included. Only the selective Darner fixes described here are included.

Tested engine SHA-256:
867B0B95CF37AFF5B6E09213313C813820EF741DF025A330AC7F097604CA4F21

Extract VI-Windows-x64.zip beside your own title executable with VI closed. Preserve saves and cache folders. On first normal launch the launcher may revalidate preparation against the new engine and saved settings; no cached preparation receipt is fabricated.
