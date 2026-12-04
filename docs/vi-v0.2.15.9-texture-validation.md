# VI 0.2.15.9 - Texture streaming recovery (Alder Lake DX12)

## Changes
- Use the same capped free-pool credit for admission, idle reclamation and descriptor-slot eviction. Previously, a fragmented pool could stop new uploads while the sweeper kept old copies for ten minutes.
- Backport Darner's 3000 MiB soft texture target and queue-aligned eviction thresholds (tyr0nsur/Darner, e3dc83a; GPL-3.0-or-later). Reclaim only eligible idle copies; preserve existing ownership checks, retirement fences and hysteresis. The soft target does not reject new allocations.
- Reclaim empty texture pool blocks when the upload queue has no room. Enable existing allocator trim and texture catch-up; stage budget 24 ms instead of 16 ms. No increase to the 80% FG memory admission limit.
- Keep the Ghosting option and FSR soft-mask implementation unchanged.

## Validation
Full locked offline Release build, cargo check, two extracted policy regression tests, packaged launch-plan validation, and an actual gameplay session on RTX 3080 with Series S, 1080p output, DLSS Quality and FSR 3 x2. The owner confirmed the improvement.

Older 0.2.15.8 session: 404 of 484 five-second room samples blocked (83.47%); median 25,438.5 deferred slot attempts per sample. Candidate: 36 of 166 blocked (21.69%); median zero; last ten samples had zero deferred attempts due to room. These sessions differ in duration and scenes, so this is not a controlled FPS benchmark or proof that all black textures are fixed. 6,773 FG-on presents, no prepare errors, at least 6,600 soft-guard dispatches, no recorded device-loss/OOM mentions in sampled candidate log.

The full Darner texture-parking/shared-memory subsystem has not been ported. Remaining pipeline omissions and other rendering defects are outside this change. No native FPS improvement is claimed.

Engine SHA-256: 67373BCCD278CFEEE5A849D7D0228F93F511E97B9DD84005EB290F17DA2CBA32
Windows archive SHA-256: 3BDB89CC88AE0DA3D0E39DCA994FFCCA652DCB35F564E9D5965775EF1BB893D4
Corresponding engine source SHA-256: 1DC2B95BF724E52A0A9506343D3F2A369DB29522AAD6288741ABC55E1B905C9E

Only pool.rs and resource.rs changed in the engine from v0.2.15.8. The launcher forwards the recovery settings. Existing save files, user configuration, title assets and pipeline cache are not included in the release.

