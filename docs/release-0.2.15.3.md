## VI 0.2.15.3 — combined runtime update

- Uncapped mode now removes the hidden 60 FPS frame interval instead of treating 1000 FPS as a finite cap.
- Restored mouse camera motion with a cursor fallback and focus/capture recovery; the launcher enables it for mouse and keyboard play.
- Redesigned F1 as a compact native settings window, with mouse and keyboard controls, live mouse/aim sensitivity, frame generation controls for the prepared backend, FPS counter, Apply and Close. Startup-only settings stay in the launcher.
- Ported the Darner late-completion texture-upload synchronization fix (cc3a00d), preserving newer refresh/dirty state. The D3D12 regression passed. Intermittent face discoloration did not appear in the sampled gameplay views, but a full-game fix is not guaranteed.

Validation: Release build, 16 play-option tests, mouse-capture regression, 2 menu tests and texture-upload regression passed. Direct executable and PLAY launch parity passed with stale and current settings. A warm-cache gameplay test confirmed zero frame interval, real mouse-driven camera movement, F1 mouse/keyboard Apply at unchanged game PID, and resumed mouse control. Test saves and settings were isolated; original user configuration and pipeline cache were retained. This is not a claim of increased native gameplay FPS or exhaustive compatibility testing.

Both archives are from the same tested build (engine SHA-256: 8A653C723195F50D56C84F21DFE09A91D3DBE6A08D462782900D300F1A666598). Alder Lake DX12 package. No game files or captures are included.
