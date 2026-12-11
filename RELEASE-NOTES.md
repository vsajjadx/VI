# VI v1.2.7.1-rc.6

Windows NVIDIA offline prerelease for Current VI and the bundled GTX runtime.

- Removed the 16×16 mosaic in local-light shadows on the tested Wave32 NVIDIA path. High ray-traced local shadows remain available. Changing local RT shadow quality in F1 now resets the renderer so the selected mode takes effect.
- Lemon keeps more of the player's silhouette during fast camera turns. At crossing edges it uses the visible source when the two original colors disagree strongly. SDR modes remain available at 2×, 3×, 4× and 6×.
- A pipeline created early for an upcoming draw can be reused by that draw. The scheduler retains up to 32 completed predictions and releases unused ones.
- During gameplay, optional pipeline work has a shared wait allowance of 8 ms per title frame. A worker can finish that work after the renderer moves on. The next launch prepares recurring expensive pipelines for the active title and GPU driver.
- The startup handoff waits for preparation to settle if a pipeline arrives after the launcher acknowledges the handoff.
- Oversized ray-tracing geometry copies can use a separate host allocation when the guest range is too small. The audited Series X executable can create its back buffers and UI surfaces at High.
- Uncapped remains the default. L2 + Share/Create opens F1, Circle/B closes it, L1 + Share/Create toggles the FPS overlay, and R1 + Share/Create switches the first-person camera. Picture starts with the frame-generation method and multiplier. The launcher defaults to PlayStation button icons.

## Verification

A fresh Series X run at 1920×1080 with DLAA, High local RT shadows and frame generation off reproduced the original night-scene grid. The corrected engine removed the grid in the same lit road and sidewalk. The classifier validated as 32 threads with zero group barriers on Wave32. The Wave64 bytecode matched the previous build.

Seven D3D12 tests on RTX 3080 covered all four Lemon multipliers, coherent camera panning, abrupt cuts, crossing edges and a replay of five captured hat-motion pairs. A separate in-game turn produced fourteen sampled interpolations at 2×.

## Install

Close the game before updating the runtime. Extract the offline ZIP and use your own compatible game files. Keep your personal data and saves. See INSTALL.md or INSTALL-fa.md and verify the downloads against SHA256SUMS.txt. The release includes corresponding source for both runtime engines.

The compact update applies to the [published VI v1.2.7.0 runtime](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.0). Extract the update and overlay the contents of its `VI/` folder onto that verified installation, then run `Validate-VI-OfflinePackage.ps1`. Its rebuilt package must match the full download's manifest.

## Credits

The Wave32 local-shadow classifier follows [LarpCity PR #3854](https://github.com/larpcity/larp/pull/3854).
