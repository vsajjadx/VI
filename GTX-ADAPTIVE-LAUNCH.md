# VI GTX compatibility 2 — adaptive launch

This is an experimental compatibility release based on the existing DXR 1.0 compatibility engine and its offline shader pack. The engine is unchanged; the launcher, runner version metadata, and tests are updated.

## Automatic launch behavior

- Use the engine's hardware probe, rather than estimating VRAM from a GPU name.
- On a confirmed NVIDIA GPU with 3500–4999 MiB detected VRAM, cap the effective stream/card budgets at 1000/2048 MB; at 5000–6500 MiB use 1500/4096; above 6500 through 8192 MiB use 2500/6144.
- Preserve explicitly lower budgets and the user's saved preferences. On larger or unrecognized GPUs, do not impose a VRAM tier. An explicit stream budget at or above the title's Series S/X default is reduced to 3500/6000 MB respectively because otherwise the engine ignores it.
- Automatic NVIDIA memory protection is enabled by default and can be disabled under Memory & Frame Pacing.
- Read the actual engine executable's NVIDIA shader-heap profile before launch. If below 1024 MiB, show a hardware-dependent recommendation and the native profile command. Driver profile changes are not executed automatically; the user must authorize and perform the one-time administrator action. A healthy existing profile is left alone.
- Automatically enable DRED for the next play session if the most recent local play log ends in DXGI_ERROR_DEVICE_REMOVED (0x887A0005). Disable this behavior or request diagnostics manually in Memory & Frame Pacing. A later successful session clears the automatic diagnostic condition.
- Keep the strict startup pipeline and disk-cache validation unchanged. No TDR, Windows security, shader compatibility, save, or cache changes are made by this patch.

## Evidence and limits

Reported GTX 1660 SUPER 5966 MiB log: default shader heap 512 MiB; Series S stream request 5000 MB was ignored because the title default was 3977 MB; card limit 4096 MB; all 83,031 startup pipelines prepared; device removed during gameplay without DRED breadcrumbs. The new limits are a conservative mitigation, not a proof of the GPU fault's root cause.

The 28 new launcher checks and 15 strict gate checks passed. The wider launcher regression run could not complete because an active VI game process correctly triggered the existing configuration guard. No physical GTX gameplay test has been performed for this revision. The inherited experimental miss-only DXR 1.0 path can produce incorrect lighting, shadows, reflections, or collision. The 4/6/8 GB policies are tested as launcher logic, not certified hardware support. This prerelease does not supersede the stable RTX release.

Install the full offline package over the previous compatibility build while VI is closed. Retain the user's saves, configuration, and cache. No game content, logs, personal configuration, or machine-specific caches are distributed.
