# VI 0.2.15.8: Ghosting reduction (Alder Lake DX12)

## Player-facing changes
- Graphics > Ghosting: On (reduce) / Off. Defaults to On for both existing profiles without this setting and new profiles.
- Both launch entries persist the same boolean and emit exactly one VI_FSR_VEHICLE_GUARD=1 or =0. Takes effect at the next start. Does not change the FPS counter, F1, native frame clock, shader cache key, or FG multiplier.
- On applies a full-width curved feather blend on the FSR 3 generated output only. The lower region uses real-frame pixels, with a smooth boundary; upper pixels remain interpolated. Off leaves normal FSR 3 interpolation. This is a fixed screen-space workaround, not a reconstruction of correct motion vectors or object detection. The effect requires a compatible full-frame SDR RGBA8 callback and typed UAV load/store support. No claim for HDR, DLSS FG, all camera modes or every GPU. The guarded region may have lower apparent temporal smoothness.

## Provenance
The corresponding engine source includes the Darner dynamic descriptor sizing backport (tyr0nsur/Darner e3dc83a), the depth/motion snapshot backport from VIctory Bogdy beta.16 (4e1be9a8843495fc0144248983cee5432d373556, credit VIctory-NVIDIA PR 3690), and VI's original soft region guard implemented against the FidelityFX frame-generation callback. The cumulative engine patch applies to v0.2.15.4 corresponding source with LF-normalized changed files. Original licenses and attribution retained. The final package uses the byte-identical engine approved during the manual driving test, not a new untested engine build.

## Verification
- Full locked offline Alder Lake Release build and shader compilation succeeded. The existing engine executable is reused unchanged.
- RTX 3080, Series S, 1080p output, DLSS Quality, FSR 3 x2: runtime recorded more than 1200 curved feather blend dispatches, zero prepare failures in sampled log intervals. Twelve driving images inspected; no previous rectangular boundary observed. User confirmed the visual fix.
- Actual packaged WinForms controls tested in both VI-Settings.exe and GTA-VI.exe: legacy profile default, On/Off/On, save/load round trip, default reset, real engine launcher-plan with the installed SDKs, and graphics layout. The toggle overrides opposite inherited switch values. FSR 2x and uncapped frame clock remain selected. These are configuration/plan tests, not a new driving test of every toggle state.
- Cumulative source patch reapplied to the exact v0.2.15.4 source and compared to the tested engine files. Windows ZIP contains only the approved launcher/runtime entries, README and license files. No game files, captures, saves, cache or external SDK DLLs are added.

Engine SHA-256: 031EBAE42A0B485180EEA9368E2050A13EDBAC8454B2D32B386EBD4A7EBF75B5
Windows ZIP SHA-256: 7D4A4E44A5327AC648C2A4A5F34A71617451046442298B3AC2835B6F5E44D073
Corresponding source ZIP SHA-256: F801312A05E2166C891E2EA971CF23C7E30E02C5397BFE45E34CDB66469F719C

