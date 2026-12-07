# VI performance candidate
Baseline: VI v1.2.3.2, 8b0e5900674e41b52f19b7ab3f690cde1fcc0507.
Port source: https://github.com/polackangry/POLSKAGUROM/tree/0326491123213ff26815ef716f38155f56a5f3cf (GPL-3.0-or-later).
Allocation suite: a08509c, CNF extras; retain authorship and source credit.
Wave32 tile allocation: CNF / DILIH; half-float interpolation: Gimzzy / DelusionFix.
Culling-first: DILIH; driver cache trim: Gimzzy / CNF.
Existing VI view-finish guard, mouse/save fixes, and strict startup policy retained.
Experimental switches are opt-in. No benchmark improvement is claimed until measured.

Additional adaptations:
- Dynamic Depth Bias: feature checks for OPTIONS16 and command-list interface 9; shadow depth bias separated from the PSO key only when supported.
- DLSS RR: experimental launch option LARP_DLSS_RR; preserves current DLSS/DLAA selection and automatically falls back on missing guides or NGX support. G-buffer is limited to the current frame; descriptor heaps are retained with their in-flight lists.
- View Finish: retain VI's existing version-aware guard, not the foreign executable hash.
- Culling: preserve required depth-pyramid and visibility pipelines; no weakening of strict startup gate.
- Fresh shader cache in G:/VI-PolskPerf-Test/cache. Never mark stale cached shaders as compatible.
- Existing texture lookup cache and per-list copy memo enabled in the test profile.
- Candidate engine build succeeded and launcher was rebuilt. No measured gameplay gain is claimed at this stage.

## Independent shadPS4 frame generation and bounded waits (local candidate)

- Source: [vsajjadx/shadPS4 compatibility-windows-2026-12-03](https://github.com/vsajjadx/shadPS4/tree/40db8606767f442a09cba544f3c3595374bea8a3), `src/video_core/renderer_vulkan/vk_frame_generation.cpp` (GPL-2.0-or-later). D3D12 adaptation under `shadfg.rs` and `shadfg.hlsl`. It keeps FSR 3.1.6 optical-flow-only preparation: flat zero depth and zero motion, zero jitter, unit scale, fixed camera. The existing FFX DX12 ABI and VI swap-chain/pacing integration remain; the old FSR generator fed by title motion/depth is unreachable. The legacy config value `fsr` now selects the new implementation.
- Source scene signature width <=48, RGB mean difference 0.08; D3D12 uses a 4x4-sampled cell approximation instead of the Vulkan mip-blit signature. Signature tickets are read only after the actual GPU submission fence. Reset/cut/invalid interval/late output suppresses the generated present; opaque output avoids inpainting alpha as display opacity. HDR/non-RGBA8 uses real frames, not a second FSR implementation. DLSS/MVFG/Ditto are separate non-default generators and remain available.
- Noncritical graphics wait budget never escalates after a skip. All requests use one shared per-frame 8ms budget. Startup, persistent compute/BRDF/decoration results and culling remain protected. It cannot guarantee that GPU/OS stalls or new essential passes never hitch. Noncritical skipped draws can be absent until compiled.
- Keep the user-confirmed working lighting/GI High settings in the active install; no change to graphics quality, saves, F1 or installed binaries while the game is running.
