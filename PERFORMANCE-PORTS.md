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

## Independent FSR pacing correction (local candidate)

- In the first shadPS4 port, the generated present waited for the exact generation fence before accepting a scene-cut readback. A half-frame deadline under graphics queue pressure could reject a healthy generation, set history reset, and cause a repeating starvation loop. The running 1.2.4.1 test showed 25 native / 27 total FPS. The exact frequency of this branch was not available in its release log.
- Scene-cut classification now selects the real or interpolated color in the GPU opaque pass itself. This uses the same direct queue and resource state transitions as the generation. The CPU submits the generated present in queue order, just as the earlier presentation path did; there is no immediate readback prerequisite. A known cut may repeat the current real frame rather than blend unrelated scenes.
- A completed previous signature can request the source algorithm's reset, but an unavailable signature or a late presentation is not a history break. The signature ticket is consumed before recording a new generation; it is checked against the exact fence and context. Nonfinite, long, first and actual discontinuous frames retain their reset safeguards.
- Release logs now record title submissions, successful extra DXGI presents, observed cuts, resets, unavailable signatures and failures, not an estimated 2x FPS. Extra presents at a cut are not evidence of distinct interpolated images.
- The three host HLSL passes compile. A standalone WARP software-adapter test verifies 5 cases (identical scenes, both sides of threshold, a hard cut, and explicit reset) and opaque alpha. This does not test FidelityFX interpolation quality. Actual RTX 3080 gameplay, driving ghosting and pacing must be validated after the user permits replacing the active executable.

## Independent FSR midpoint pacing (local candidate)

- User reported slow-feeling motion after queue-order fix. A 10 s DXGI ETW sample (326 Present starts, one swap chain) measured 32.7 application presents/s at about 16.3 native FPS: median gap 2.75 ms, 163 gaps below 5 ms, 162 above 35 ms, p90 61.22 ms. Typical alternating gaps 0.5/60 ms. These are CPU Present submission times, not physical scanout or proof of slowed simulation. GPU 100% busy; Reflex tick sleeps 0.0 ms; no missing pipeline draws in the sample.
- Cause in source: standalone FSR schedules its real frame at half the measured native period and then shifts it again by an anchor wait that may be another half period. Under load the real frame is submitted immediately before the next generated frame.
- Only standalone FSR now uses an absolute midpoint from the generated Present submission start. No additional fence shift; queue ordering and scene-cut GPU fallback remain. No simulation-time, quality, VRAM, launcher, or other FG backend changes.
- Release telemetry distinguishes pacer real presents, catch-up real presents and max deadline overshoot. Midpoint regression checks the actual scheduling helper across measured frame intervals and the old near-next-frame behavior. Validate with repeat ETW and real gameplay after authorized restart.

## VI 1.2.4.2 release FG policy

- User verified the original moving-vehicle ghosting is gone with the independent shadPS4 FSR and midpoint fix. Preserve that renderer and its pacing logic in this release. Native DLSS remains offered only on supported hardware. Old MVFG and Ditto generation paths are retained as source for development but no longer offered or selected in release; old preferences migrate to FSR. No Lemon FG claim.
- Launcher and F1 use the same generator choices; FSR is SDR 2x, explicit Off remains available. Backend changes clamp and save the multiplier atomically. No optional Streamline/unlocker downloads; release uses bundled NGX.

- Release dependency gate checks the complete local DirectX/SDL/VC++/DLSS/FSR file set and hashes before startup. SDL 3.4.22 official win32-x64 archive digest 274a51d063f1e66dc4a529af80e52e5f9de382be3f045b84f0560d76b277f417. Existing cache and saves are retained. The selected fresh profile uses High lighting and GI; existing preferences keep their values.

## FG static-zero input / compact signature optimization (unreleased)

- Static depth and motion are read-only SDK inputs and remain zero. Clear their UAVs only for the first successful submission of a context, not every frame or scene reset. Mark initialization only after the actual command-list submission and SDK success, so failed recordings retry.
- Replace the full previous-color texture with a 16-byte structured element per signature cell. Preserve the same 4x4 bilinear samples, RGB sums, 0.08 cutoff and reduction; a reset seeds the compact history, a resource-specific UAV barrier orders every generation. At 1920x1080 this removes an 8,294,400-byte full-size previous texture in favor of 7,680 bytes (not accounting for allocation alignment), one full-frame copy and two full-resolution zero writes per generated frame.
- This is estimated bandwidth/resource reduction, not a measured native-FPS gain. Keep the published release untouched until real-game tests validate identical artifact behavior and improvement.

- WARP test executed five sequential history/reset/threshold cases against all 512 pixels per case with the exact new compiled CS. All passed. Three HLSL PSOs compiled. Static invariants confirm initialization is marked only after success and midpoint pacing is unchanged.

## Dedicated card slab replenishment (unreleased)

- In the optimized FSR run, actual card stock deadline misses were 1 + 2 during initial world load and 1 later; no card slab bound or budget refusal in those windows. The burst window served 4971 copies, committed 342, including 315 burst misses. The existing diagnostic is retained, not silenced.
- Previously one below-normal worker completed PC heap/zero/retirement tasks before servicing VRAM stock; rare requests could accumulate a stale timestamp before eligibility and a global budget-refused flag applied to unrelated classes.
- Separate normal-priority DEFAULT-heap refill worker; original shared worker fallback if spawn fails. Separate wake, empty classes/oldest demand first, one allocation per eligible class per turn, repeat without sleeping on progress. For 64 KiB stock request at one heap and refill to two; rare classes remain gated at 16 asks and use one heap-equivalent goal. Stock and request age are synchronized under their existing class lock. Per-class budget outcome and actual reply timestamps; no waiting in take_card, no removed retirement/fill/reference checks. Heap and VRAM targets unchanged. An entirely failed placement no longer retains an empty allocated heap.
- These are source corrections, not proof of zero runtime misses. A restarted, matched world-load trace must verify all original error counters and actual committed-copy fallback counts.

- Three exact extracted Rust tests passed for rare-class eligibility timestamps, refill hysteresis/pending demand and isolated budget/late diagnoses. Native D3D12 scheduling behavior still needs a game run.
