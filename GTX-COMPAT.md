# VI GTX compatibility experiment
Base: c9828b063f83ade214d8ecd628af467c83f5e21d (VI v1.2.6.1).
Reported GTX 1660 SUPER, DXR 1.0, Series S / 1080p: 60,555 of 60,619 PSOs ready; 64 compute replacements refused (0x80070057). These programs use inline ray queries requiring DXR 1.1.

Build 64 existing HLSL programs for both heap sizes with scripts/build-gtx-compat.py. They retain original non-ray operations and output writes but return a miss for every ray. The host chooses these separately compiled, validated DXIL files on a confirmed DXR 1.0 device only, after validating all 64 pairs. No synthetic success or skipped PSOs. Supported DXR 1.1+ devices always use the ordinary replacement set. Production selection has no force-compatibility environment override. The hardware probe and startup log report the automatic mode.
This is degraded compatibility, not software ray tracing: GI, reflections, shadows and ray-based collision may be incorrect. No claim of GTX gameplay until actual tester verification. Other unsupported shader/mesh capabilities are not emulated. No quality, save, launcher, frame generation or strict PSO gate change on RTX. Never publish as stable before real gameplay checks.

To build sidecars:
python scripts/build-gtx-compat.py --source engine/shaders/replace --output compat-build --dxc PATH_TO_DXC
Copy compat-build/no-dxr into the runtime bin/shader-replace beside the ordinary replacements. Include all 128 DXIL files in the package manifest; do not copy the intermediate source directory or personal files.


## Adaptive indirect light (experimental)

Based on LCPD15/VIctory_LCPD15 (GPL-3.0-or-later), commit f890cb55679b877beeabd8162d47688fe708a252, ambient.rs; the original diffuse resolve insertion point is attributed there to beloooo. Darner documents a similar scene-derived approach and a 0.8 light share. VI adapts five diffuse passes and an explicit initialization pass, uses the actual bound descriptor-list entries, and orders the shared buffers across host queues. The 64x36 radiance cells are gathered at 80x45 points to limit cost on 6 GB cards. The injected component is capped; existing diffuse lighting is not reduced. One-bounce feedback prevents the approximation from amplifying itself. The six shaders are compiled at build time and embedded, and PSOs are created at device setup. Native DXR 1.1+ rendering remains unchanged.

The release build cannot force the compatibility mode on a supported adapter. The non-default Cargo feature vi-ambient-probe is for an explicitly separate local test executable only, with VI_AMBIENT_PROBE=1. Never distribute a probe build. The indirect-light estimate is approximate, limited to verified direct resolve/radiance dispatches; no speculative reflection/air rewrite, fake ray hits, or exposure boost. GTX gameplay and scene-matched visual testing are required before claiming a lighting fix.

### ReflectiveCaustics depth binding
The live probe identified compute shader 34fb51b8a0312e82: its radiance pass runs, but the fixed resolve depth slot can name stencil. LCPD upstream documents this exact variant. The fallback scans only the current stage's bound SRVs, requiring a depth-family allocation, a float depth view (not stencil), matching dimensions and a unique resource. No ambiguous descriptor is written. Bounded diagnostics record actual bound views when the pass must be skipped.
