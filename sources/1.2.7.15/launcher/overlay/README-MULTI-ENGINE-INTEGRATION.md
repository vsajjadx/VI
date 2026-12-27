# VI Multi-Engine Launcher 1.2.7.16-rc.1 — Preview Overlay

This is a **pre-release overlay** for an existing compatible VI multi-engine installation. It is not a standalone game or full-runtime package. It does not contain game files, saves, the legacy Native engine runtime, or third-party Menyoo DLL.

## Included components

- Launcher and Play stub: **1.2.7.16**.
- VODKA: **0.9.2**.
- Tequila: **0.5.2**.
- Existing enriched per-engine settings schemas and key maps.
- VI F1 menu integration and VI-style compact performance HUD work.
- Trainer entry points: F3 and DualSense Share + Circle.

## Install

1. Close VI, all engine processes and the game.
2. Extract this archive.
3. Run `Install-VI-MultiEngine.ps1` with PowerShell. Add `-TargetRoot` for the existing VI installation directory.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Install-VI-MultiEngine.ps1 -TargetRoot "G:\GTA6.Xbox.v1.0.2.1"
```

The target must already contain `bin\VI-Engine.exe`, `vi-launcher.json` and `VI-Native.json`. This overlay does not download components, launch the game, or replace the full Native runtime. The installer creates a timestamped backup and preserves profiles, Native runtime, game files, saves, data, logs and caches.

## Controls

- F1: in-game VI settings menu.
- F2: frame-generation toggle.
- F10: FPS/performance overlay.
- DualSense menu: L2 + Share/Create.
- DualSense FPS overlay: L1 + Share/Create.
- DualSense first-person: R1 + Share/Create.
- Trainer: F3 or Share + Circle.
- Frame-generation controller chord: unassigned by default; F2 remains available.

## Verification performed for this preview

- Launcher binaries built and file versions inspected as **1.2.7.16**.
- Installer dry-run (`-WhatIf`) against `G:\GTA6.Xbox.v1.0.2.1` completed.
- VODKA Overlay suite: **56 passed**.
- VODKA FPS/FG label test: **1 passed**.
- VODKA HLE targeted frame-generation tests: **3 passed**.
- VODKA menu-close test using the F6 first-person binding: **1 passed**.
- VODKA controller remap targeted tests: **2 passed** after fixing released-trigger baseline handling.
- Tequila FG-label tests: **2 passed**.
- Tequila GPU suite: **2,844 passed; 4 historical cache-compatibility tests failed**.
- VODKA aircraft pitch test for F7 remains unresolved; broader VODKA HLE tests also contain failures outside this preview's targeted checks.
- No full gameplay launch, live DualSense test, or end-to-end shader pre-compilation session was run for this preview.

## Release status and limitations

This is a **pre-release**, not a stable feature-parity release. Current VI parity is still in progress. Do not treat all FPS/FG, DualSense audio, pipeline preparation, input, and runtime behaviors as fully verified. Legacy engine choices/source were not removed. The installer is a non-destructive overlay and does not delete old engine source or runtime directories.

See `vi-multi-engine-manifest.json` for exact build hashes and validation scope.