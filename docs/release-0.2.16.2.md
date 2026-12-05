## VI 0.2.16.2 - Preview

- VI-branded launchers, engine, runtime manifest, offline dependency manager and runner.
- Restores normal startup with the existing cache; disables the crashing same-process full pre-entry PSO pass. Full recorded-pipeline preparation remains a separate explicit action.
- Preserves uncapped setting, custom keyboard mappings, mouse and aim sensitivity, live VI menu and F1/F2/F10 integration.
- Offline dependency validation/repair, vendor download/import controls.
- Includes redistributable DirectX Agility SDK, SDL3 and replacement shaders. Matching DLSS/FSR files require vendor import; no automatic download during preparation.

Validation: exact engine reached gameplay at 1080p, DLSS Quality, FG off. Samples included 32-38 FPS, not a sustained benchmark. A later GPU device removal (0x887A0005) remains unresolved. Three pre-existing compute PSOs remain unsupported. 91,027/91,030 previously checked recipes were ready. The renamed local build reached the game window; sustained gameplay and hotkeys still require validation. This is a preview, not a stability or zero-stutter claim.

The corresponding source is provided in VI-Engine-Source.zip, including the GPL-3.0 upstream larp source and VI modifications. No game executable, title assets, save files, captures or user caches are included.