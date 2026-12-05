## VI 0.2.16.3 - Pipeline Preparation and Compute Compatibility (Preview)

- Play now prepares the recorded pipeline set in a separate process. The title starts only after successful preparation and process exit; startup progress is shown in the launcher.
- Fixed three compute PSOs that required Wave64 on a Wave32 GPU. Three targeted group-shared implementations preserve the 1024-thread group and classification/counting operations.
- Preserved VI settings, existing compatible cache, custom keyboard mappings, mouse/Aim sensitivity, F1 live settings, F2 FG toggle and F10 FPS display.
- Local offline dependency validation and repair remain available. No automatic dependency downloads during preparation.

### Verified startup result (RTX 3080, existing cache)

| Metric | Result |
| --- | ---: |
| Recorded PSOs checked / ready | 91,705 / 91,705 |
| Loaded during independent preparation | 91,702 |
| Newly compiled and written before Play | 3 |
| Preparation failures | 0 |
| Pending at release gate | 0 |
| New PSO compiles at title startup | 0 |
| Title startup PSO refusals | 0 |

All three replacement shaders passed DXIL validation and real RTX 3080 pipeline creation. Five isolated WARP dispatch tests matched CPU-reference output, including partial/empty groups and output guards. The installed title reached a responding menu at approximately 60 FPS. This is not a sustained gameplay benchmark or a proof of all-scene visual correctness. Later title-generated PSOs can still require preparation. The earlier Device Removed error remains unresolved.

### Installation

This preview is intended for an existing compatible VI cache. Back up your previous runtime, configuration, saves and cache before updating. Play checks for a recorded pipeline book and existing blobs; a fresh installation without that cache is not supported by this build's Play path. No game files, title-derived shader containers, user cache or saves are supplied.

The runtime bundle includes DirectX Agility SDK, SDL3 and 88 replacement shaders with metadata. The 163-entry manifest describes all dependencies, including three DLSS/FSR vendor DLLs which must be supplied separately using the existing Download/Import controls or an existing matching local bundle. The publisher does not redistribute those three vendor DLLs.

This is a pre-release. Corresponding engine and launcher sources are supplied in VI-Engine-Source.zip, including the three HLSL corrections, the original upstream GPL-3.0 source and attribution.
