## VI v0.2.16.31 - Input hotfix, rendering updates and faster warm startup

This is the official Windows x64 portable/offline release, incorporating the locally tested v0.2.16.28 through v0.2.16.31 engine and launcher changes. It supersedes v0.2.16.27. The game itself is not included.

### Changes
- Selective integration of Larp v1.1.12 performance, resource lifetime, memory, descriptor, DirectStorage, ray-tracing and runtime-dispatched CPU optimizations; preserve generic x86-64 compatibility.
- Texture publication / filled-mip-level and culling-chain correctness changes adapted from PRs #403 and #764.
- Wave32 shader translation, tiled shadow, descriptor and copyback changes adapted from PRs #432, #1249, #1347, #521, #519, #1033 and #710. Fourteen replacement compute shaders updated; original contributors credited in the integration notes.
- Reduce CPU memory-directory and recipe-catalog allocations. Reuse scoped, compatible native PSO receipts, without bypassing the translator fingerprint or invalidating the cache for the audited input-only hotfix.
- Fix Auto input ownership when mouse capture is On; deliberate physical gamepad input can reclaim ownership from keyboard mode; mouse camera motion cannot compete with the active controller. Preserve explicit keyboard-only and controller-only modes.
- Correct the build-script source-directory lookup and executable version resource.

### Verified on the local Windows test system (RTX 3080)
- Release-mode engine/launcher build and version smoke test passed; baseline CPU target retained.
- Package integrity: 673 files, 322 offline dependencies; 83,654 portable catalog recipes retained.
- Five input ownership regression tests passed. DualSense connection, Auto routing and adaptive-trigger report acceptance observed in the actual game log.
- The exact v0.2.16.31 installed build reached gameplay: 95,356 startup pipelines ready; 95,100 cached, 260 loaded, zero newly compiled, zero pending, zero startup failures. Existing saves were unchanged during installation.
- No new hardware matrix, cold-cache or isolated network-blocked gameplay certification. Physical controller button response and same-scene FPS improvement have not yet been confirmed.

### Known issues
- Persistent black ground/material patches remain in some scenes. The integrated rendering PRs are not a verified fix for that symptom; several are experimental upstream changes.
- A first run after changing the shader translator or driver may still require translation/compilation. Cache reuse does not mean all native D3D12 objects are already resident in RAM.
- Some gameplay hitches remain. Do not delete the user's saves or existing compatible cache when updating.

### Downloads
Extract the portable ZIP over the existing VI runtime only when the game is closed, retaining the game files, personal save data and compatible cache. Use the included launcher; no game executable is distributed. Verify archives using SHA256SUMS.txt. The separate source ZIP contains the corresponding engine, launcher and build scripts.
