## VI v0.2.16.24 - Offline Preview

Latest offline build. Includes all 322 runtime manifest entries and 83,654 recorded pipeline recipes.

- Selected upstream LARP 1.1.8 descriptor synchronization, view lifetime and GPU resource retirement changes.
- Water/volumetric and LDS compatibility changes, with the D3D12 global-barrier 1331 crash fix.
- Existing offline dependency verification, persistent cache, automatic SSD/NVMe selection and startup presentation gate retained.

Validation: 27 engine tests passed, one optional test ignored. On the existing RTX 3080 test installation, 95,344 known pipelines were ready, with 15 startup compiles and no preparation or cache-write errors. Gameplay was observed, but water/shadow artifacts and intermittent stalls remain. FPS improvement is not certified by a matched benchmark. This is a preview, not a stable release. No additional testing was performed for publication.

Extract the complete offline ZIP, open VI-Settings.exe and select your own compatible title files. Windows/.NET Framework 4.8 and compatible installed GPU drivers are required; the CPU build target is alderlake. Preserve your existing saves and cache. No game files or personal data are included. Corresponding source and independent vendor license notices accompany the package.

Engine SHA-256: 6D478B7FF087D0F1ABF4A24CCAE6C4C47E1F5D63E69405D6FC924B59A07ECCAE