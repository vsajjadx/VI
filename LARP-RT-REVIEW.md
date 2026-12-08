# LarpCity no-inline-ray compatibility port (experimental)
Source: larpcity/larp #1918 / kazmc99/larp 44f80191e869dd7b2413f033445cd2a92081040b.
This branch adds the upstream compiler's defined BVH-node misses, feature-bit
validation and replacement selection to VI. Five non-translating shadow
programs use the already validated compatibility sidecars. Other translated
ray programs retain their console walks with a defined miss, not host queries.
The full 128-sidecar pack remains validated for conservative startup.
Automatic runtime GTX settings follow #1918, including raster sun shadows
and safe minimum ray-shadow/GI settings, without rewriting stored preferences;
native DXR 1.1+ remains unchanged. The ambient DepthFix is retained.
No capability bypass, dropped-pipeline success, or exposure boost.
Translator identity changes: a separate cache is required, including
a one-time retranslation on RTX; never alias older cache identities.
Existing sampler priming (#1858) was verified in live VI logs.
PR #1918 is open and its GTX 1660 Ti test is the author's report.
SSR #3251 and wave32 shadow #432 are separate visual candidates, not claimed fixed here.
No physical GTX 1660 Super or matched visual verification yet.

The shared trace_shadow_rays.hlsli is the exact upstream #1918 conditional patch. Its five programs are built with LARP_NO_INLINE_RT and ByteAddressBuffer macro from the original HLSL, both heap layouts. The remaining 118 unused sidecar files are retained and validated for pack compatibility. GIMZZY 3.0.0 metadata: XSEmu PR #694 reports no public source repository; its Darner soft-edge attribution is not evidence that it fixes this exact GTX issue.


## Regression audit ? temporal wall lighting
Reported stable on VI v1.2.6.1 (before the GTX compatibility work). The active
private probe on RTX 3080 uses translated-miss compatibility and the new
diffuse pass. The local comparison identified a concrete deviation from
LCPD15/VIctory_LCPD15 f890cb55679b877beeabd8162d47688fe708a252: VI capped
only the estimate, retaining arbitrary stale title probe irradiance via
max(was, found). Restore the upstream chromatic rejection and luminance
bound on was; keep the existing estimate cap and the same one-bounce
feedback. This targets the newly introduced path, not FG or native RT.
No change to the shader translator, title graphics settings, native
replacement files, FG, or exposure. Actual causal attribution requires
same-scene validation of this rebuilt private probe.
