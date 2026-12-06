## VI v0.2.16.34 - Frame generation, late PSO deferral and rendering integration

Windows x64 portable/offline release. This is the exact locally installed .34 build, including the .32 and .33 changes. It supersedes v0.2.16.31. This release does not include the game or personal save data.

### Changes
- Adapt Larp PR #392: limit CPU-side loose memory windows to gaps outside GPU-owned ranges; preserve the diagnostic for genuine overlap.
- Improve measured graphics PSO residency, prioritize observed costly creation, respect the configured history limit (up to 8192), and stop optional retention when physical or commit headroom is low.
- Add Late PSO skip mode under Performance. Maximum (default) defers late non-lasting graphics without known UAV/raw-memory writes or culling, including new PSOs. Full is an explicit experimental mode which also defers late compute, bake and culling. Full can lose persistent outputs and cause visual corruption. Protected and Conservative remain selectable. Startup preparation stays strict; deferred PSOs are queued for real creation rather than declared ready.
- Adapt merged Larp PR #1293: integer image loads use integer DXIL lowering when their consumers establish an unambiguous integer type. Fix an obsolete Wave32 test without relaxing the production guard.
- Integrate Larp PR #84: copy scene colour before the known interface composite and pass HUDless input to FSR and NGX. Separate UI planes continue to bypass interpolation.
- Adapt scoped changes from #1584 and #719: bounded capture and motion-vector/depth rings, lifetime leases, matching submitted captures, exact active-rectangle complement, copy of native pixels outside the active scene, explicit output subrects, and native-frame fallback on a known missing HUDless capture. No arbitrary border crop or new effect disable.
- Use read-only pipeline probes for FG capture. Keep DualSense input ownership and previous offline and generic x86-64 compatibility fixes.

### Verified
- Exact engine/launcher release build passed; executable version 0.2.16.34.
- Package integrity: 673 files, 322 offline dependencies, unchanged portable catalog of 83,654 recipes.
- Previous .33 checks: 22 non-hardware shader tests, 4 region tests, 4 residency-selection tests, and 1 late-skip policy test passed.
- .34 checks: 4 FG regression tests (including 20,000 rectangle sets), 10 catalog tests. A synthetic D3D12 equivalent border-copy and barrier probe on an RTX 3080 returned 621 correct border pixels, 2451 unchanged interior pixels, and zero mismatches.
- Exact readiness/native scope compatibility with the audited .33 build confirmed. The .33/.34 shader translator differs from .31: the first launch can require substantial additional preparation.
- Locally installed .34 verified by SHA-256. Startup observed in the real log; the local manual save and all 12 save files were preserved during installation.

### Validation limits / known issues
- The exact .34 build has not yet completed its first full startup in the recorded local verification. In-game FG doubling, yellow edge flicker, black surfaces, stability and same-scene frame-time improvements remain unverified. Synthetic tests validate their specified operations, not the whole game.
- Newly encountered graphics and compute states can still need creation; optional deferral trades missing draws for less waiting. Full Skip may cause persistent visual corruption. No claim of complete pipeline discovery or zero gameplay stutters.
- Keep existing saves and cache when updating. No game assets or personal data are bundled.

### Downloads
Extract the portable ZIP over the VI runtime only with the game closed. Retain the existing game files, personal save data and compatible cache. Verify both archives with SHA256SUMS.txt. The source archive includes corresponding source and build scripts.
