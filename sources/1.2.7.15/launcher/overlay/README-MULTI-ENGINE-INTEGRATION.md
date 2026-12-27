# VI Multi-Engine Launcher 1.2.7.16-rc.1 — Preview Overlay

This is a **pre-release overlay** for an existing compatible VI multi-engine installation. It is not a standalone game or full-runtime package. It does not contain game files, saves, the legacy Native engine runtime, or third-party Menyoo DLL.

## Included components

- VI Settings launcher and Play stub: **1.2.7.16**.
- VODKA: **0.9.2** — rebuilt from the latest local source changes.
- Tequila: **0.5.2**.
- Existing enriched per-engine settings schemas and key maps.
- VI F1 menu integration, FPS HUD and Frame Generation integration work.
- Trainer entry points: F3 and DualSense Share + Circle.

## Install

1. Close VI, all engine processes and the game.
2. Extract this archive.
3. Run Install-VI-MultiEngine.ps1 with PowerShell. Add -TargetRoot for the existing VI installation directory.

~~~powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Install-VI-MultiEngine.ps1 -TargetRoot "G:\GTA6.Xbox.v1.0.2.1"
~~~

The target must already contain bin\VI-Engine.exe, vi-launcher.json and VI-Native.json. This overlay does not download components, launch the game, or replace the full Native runtime. The installer creates a timestamped backup and preserves profiles, Native runtime, game files, saves, data, logs and caches.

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

- Launcher binaries built; VI-Settings.exe and GTA-VI.exe report file version **1.2.7.16**.
- Installer preflight and -WhatIf against G:\GTA6.Xbox.v1.0.2.1 passed. No installation was performed.
- VODKA Release rebuilt; vodka --version reports **0.9.2**.
- VODKA Overlay suite: **56 passed, 0 failed**.
- VODKA targeted Frame Generation/HUD tests: **4 passed**.
- VODKA targeted menu-close and controller-remap tests: **3 passed**.
- Tequila targeted FG-label tests: **2 passed**.
- Tequila HLE suite: **250 passed, 0 failed, 5 ignored**.
- Tequila GPU suite: **2,844 passed; 4 historical v0.7.2 cache-compatibility tests failed**.
- Broader VODKA HLE suite: **893 passed, 31 failed, 3 ignored**. An aircraft-pitch reachability test for F7 remains unresolved.
- Trainer input tests: **9 passed, 0 failed**; Menyoo DX12 binary hash and local LARP loader path were checked.
- The VODKA/Tequila --version smoke tests and launcher UI/schema smoke checks passed.

## Not verified

- No game session or end-to-end gameplay launch was run.
- Live DualSense speaker/audio response was not tested.
- End-to-end pre-launch shader/pipeline compilation and closure of the preparation window before game process creation were not tested in this release pass.
- The four Tequila historical cache tests and 31 broad VODKA HLE test failures remain unresolved.

## Release status

This is a **preview pre-release**, not a stable feature-parity release. Legacy engine choices/source were not removed. The installer is a non-destructive overlay; it does not delete old engine source or runtime directories.

See vi-multi-engine-manifest.json for binary hashes and the exact validation scope.