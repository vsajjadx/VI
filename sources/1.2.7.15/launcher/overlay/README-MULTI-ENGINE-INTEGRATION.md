# VI Multi-Engine Launcher 1.2.7.14 — Offline Update Overlay

This archive updates an existing compatible VI multi-engine installation. It is **not a standalone game or full-runtime package**. It contains no game files, saves, Native engine runtime, or third-party Menyoo DLL.

## Included components

- Launcher and Play stub: **1.2.7.14**.
- VODKA: **0.9.2** — 268 engine-specific settings.
- Tequila: **0.5.2** — 135 engine-specific settings.
- Dynamic engine settings tab: shown only when VODKA or Tequila is selected; hidden for Native.
- DualSense speaker, haptics, lightbar, touchpad and adaptive-trigger settings forwarded to both LARP-derived engines.
- Pipeline progress parser displays completed/total and percentage. Preparation window closes before game process creation.

## Install

1. Close VI, all engine processes and the game.
2. Extract this archive.
3. Run `Install-VI-MultiEngine.ps1` with PowerShell. Add `-TargetRoot` for the existing VI installation directory. Use an elevated PowerShell window only if the target folder requires it.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Install-VI-MultiEngine.ps1 -TargetRoot "G:\GTA6.Xbox.v1.0.2.1"
```

The target must already contain `bin\VI-Engine.exe`, `vi-launcher.json` and `VI-Native.json`. The installer creates the VODKA and Tequila engine directories if they are missing. The installer refuses to proceed if required files are missing or a game/engine process is running. It creates a timestamped backup of replaced launcher/engine files and preserves the profile, Native runtime, game files, saves, data, logs and caches.

This overlay does not download components or launch the game. It does not replace the full Native runtime. Do not use it as an installer for a clean game folder.

## Controls

- F1: in-game settings menu.
- F2: frame-generation toggle.
- F10: FPS/performance overlay.
- DualSense menu: L2 + Share/Create.
- DualSense FPS overlay: L1 + Share/Create.
- DualSense first-person: R1 + Share/Create.
- Frame-generation controller chord: unassigned by default; F2 remains available.
- Mouse sensitivity, aim sensitivity, wheel weapon mode and inversion are synchronized into engine bindings.

## Optional Menyoo DX12 trainer

Menyoo is not included. It must already be installed and verified locally at `bin\mods\MenyooDX12.dll`, with its `bin\menyooStuff` data present. The original DLL is not modified or redistributed.

- Supported engines: Native VI, VODKA 0.9.2 and Tequila 0.5.2.
- Toggle: **F3** or **DualSense Share + Circle**.
- Navigation: D-pad or arrow keys; Cross/A/Enter selects; Circle/B/Backspace goes back.
- VODKA/Tequila use the LARP mod loader environment (`LARP_MODS_DIR=bin\mods`, `LARP_NO_MODS=0`) only when the trainer is enabled and verified.
- Navigation debounce: 70 ms; initial repeat delay: 360 ms; repeat interval: 115 ms; input pulse: 36 ms.

## Verification and limitations

- Trainer input tests: **9 passed, 0 failed** (5 Native, 2 VODKA, 2 Tequila).
- Launcher build and startup smoke test: passed.
- UI/schema and installer checks: passed.
- Installed VODKA and Tequila hashes match the packaged binaries.
- Menyoo DLL hash verified locally; the DLL is external to this archive.
- **No game session, gameplay launch or shader compilation was run for this overlay.** The trainer's sustained in-game behavior has not been claimed as verified. Launch the game manually after installation.

See `vi-multi-engine-manifest.json` for binary hashes and exact validation scope.

