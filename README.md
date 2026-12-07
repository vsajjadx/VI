# VI 1.2.3.2 — Full Windows NVIDIA runtime

VI launcher and live controls integrated into the complete official Larp v1.2.3 engine. Original project and contributors: https://github.com/larpcity/larp . GPL-3.0-or-later; see engine/LICENSE.

Upstream commit: eb85fe362f24b4c7379e20e68ad657e33910d0b6.
The untouched upstream source is preserved in branch larp-v1.2.3-full.
This branch retains the complete engine, with VI-facing naming, launcher, input, and live-settings integration. Internal compatibility identifiers and upstream attribution are retained. The previous experimental VI renderer, frame-generation image patches, and PSO catalog are not transplanted.

## Windows usage

Use VI-Settings.exe to select your own game directory and adjust settings. GTA-VI.exe and VI-Series-S/X.cmd use the same launcher and configuration. No game files are included.

- F1: VI live settings, mouse sensitivity, aim sensitivity, frame generation and FPS.
- F2: toggle the supported native FG multiplier.
- F3/F6: mouse capture.
- F9: native performance overlay.
- F10: FPS counter.
- F11: full native settings.
- VI weapon-wheel mode or native wheel mode, with native direct mouse camera and customizable VI bindings.
- All upstream runtime components and 174 original DXIL replacements are packaged. Independent upstream-style scripts remain under VI-Native-*.

Use a separate cache for the new engine. Old VI caches and save data are not bundled. Save migration is a separate, verified local operation. Unsupported old VI-specific controls are omitted rather than exposed as inactive options. The shader scan is not a guarantee of complete PSO coverage.

## Build

The workflow vi-1.2.3-full.yml builds the Windows executable and launchers, verifies the official FULL archive SHA-256, preserves every upstream packaged file with renamed public entry points, and generates a full runtime integrity manifest. See scripts/package-vi-1.2.3.py.

Build completion and launcher smoke tests do not establish gameplay performance or visual correctness; those require a real gameplay run.

## 1.2.3.1 tested startup hotfix
The launcher gates visible game-window handoff on successful preparation of recorded and observed startup PSOs, including cache-write receipts, and defaults controller prompts to PlayStation. Internal title execution during hidden discovery is intentional. The verified Series S run completed 83,757 of 83,757 known PSOs with zero pending or failed PSOs. Unknown later gameplay PSOs and other hardware profiles are not certified by this test. Release archives contain no game files, personal settings, saves, or machine-specific cache.

## 1.2.3.2 selected NVIDIA baseline

- Defaults: Series X, explicit 1920x1080 output, DLAA, FSR 2x, Reflex Boost, FPS cap 1000, 8 ms late graphics pipeline budget, and 5000 MB streaming budget. A fresh install seeds the selected graphics INI; existing user settings are not overwritten.
- Checked UI-pool sizing for the audited local Series X 1080p layout; other local Series X resolutions are rejected rather than guessed.
- XGameSave registers the async request before committing an update.
- Cursor auto-capture and hiding on the window-owning thread, including focus recovery and UI release.
- Startup pipeline handoff remains strict, using recorded and observed recipes. Later unseen pipelines can still compile. The 8 ms budget is not a universal stutter fix.
- Optional third-party add-on information is included; the unsigned third-party DLL has no redistribution grant and is not included in the public package.

The settings are the selected local RTX 3080 baseline, not a guarantee of 30/60 FPS or compatibility on all PCs. No game assets, saves, machine-specific paths, or caches are distributed.
