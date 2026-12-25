# VI — Multi-Engine Launcher Update 1.2.7.14

VI is a Windows x64 game-compatibility and rendering project. This repository contains the VI engine and launcher sources, integration work, build instructions, verification records, and release links.

> **Latest update: 1.2.7.14 — Multi-Engine Launcher (offline overlay)**
>
> [Open the 1.2.7.14 release](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.14) · [Download the overlay ZIP](https://github.com/vsajjadx/VI/releases/download/v1.2.7.14/VI-MultiEngine-Launcher-1.2.7.14-overlay.zip) · [SHA-256](https://github.com/vsajjadx/VI/releases/download/v1.2.7.14/SHA256SUMS.txt)
>
> This is an **update overlay**, not a standalone full game/runtime package. It updates an existing compatible VI multi-engine installation. It does not contain game files, saves, the Menyoo DLL, or the full native runtime. Read the release notes and check the SHA-256 file before installing.

## What 1.2.7.14 changes

- Updates **VI-Settings.exe** and **GTA-VI.exe** to launcher version **1.2.7.14**.
- Integrates three selectable engines: **Current VI (Native)**, **VODKA 0.9.2**, and **Tequila 0.5.2**.
- Engine-specific settings are dynamic: the VODKA or Tequila settings tab appears only when that engine is selected; it is hidden for Native. VODKA exposes 268 settings and Tequila exposes 135.
- Keeps the launcher’s existing profile, Native runtime, game files, saves, data, logs and compatible caches. The installer backs up the files it replaces.
- Sends the supported DualSense speaker, haptics, lightbar, touchpad and adaptive-trigger settings to both LARP-derived engines.
- Shows shader preparation progress as a completed/total count and percentage. The preparation window is closed before the game process is spawned.
- Integrates the optional Menyoo DX12 trainer path with all three engines, subject to the external trainer files being present and verified.

## Install the 1.2.7.14 overlay

1. Close VI, all engine processes and the game.
2. Keep a backup of your saves and settings. The installer also creates a timestamped backup of the launcher and engine files it replaces.
3. Extract the release ZIP.
4. Run `Install-VI-MultiEngine.ps1` from an elevated PowerShell window if your game folder requires administrator access. Set `-TargetRoot` to your existing VI installation folder.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Install-VI-MultiEngine.ps1 -TargetRoot "G:\GTA6.Xbox.v1.0.2.1"
```

The target must already contain the VI Native runtime (`bin/VI-Engine.exe`) and launcher profile files (`vi-launcher.json` and `VI-Native.json`). The installer creates the VODKA and Tequila engine directories if missing, and refuses to proceed if required base files are missing or a game/engine process is running.

The overlay preserves the existing game image, saves, user data and Native engine. It replaces the launcher, runner, VODKA and Tequila binaries and their settings schemas. It does not download components or launch the game. Do not extract this overlay over an unrelated or clean game directory.

## Engines and launcher controls

| Engine | Runtime | Engine-specific settings |
| --- | --- | ---: |
| Current VI | Native VI runtime already in the installation | Native settings |
| VODKA | 0.9.2 | 268 |
| Tequila | 0.5.2 | 135 |

The launcher changes its engine-specific settings view when the selected engine changes. It does not keep VODKA or Tequila tabs permanently visible while Native is selected.

| Action | Keyboard | DualSense |
| --- | --- | --- |
| Open VI settings menu | F1 | L2 + Share/Create |
| Toggle frame generation | F2 | No pad chord assigned by default |
| Toggle FPS/performance overlay | F10 | L1 + Share/Create |
| First-person camera | — | R1 + Share/Create |
| Menyoo trainer menu, when enabled | F3 | Share + Circle |

Mouse sensitivity, aim sensitivity, mouse-wheel weapon selection and inversion settings are synchronized into the engine bindings. The launcher retains the selected engine and its per-engine settings in the existing profile.

## Menyoo DX12 trainer

Menyoo is an optional third-party single-player trainer. It is **not included** in VI or in the 1.2.7.14 overlay. Obtain the original compatible Menyoo DX12 package from [its author](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0), and install it using the trainer's own instructions. The verified local installation is expected at:

- `bin/mods/MenyooDX12.dll`
- `bin/menyooStuff/` (trainer data and configuration)

When the trainer is enabled and its files pass verification, VI configures the Native mod path or the VODKA/Tequila LARP mod-loader environment. The original Menyoo DLL is not modified or redistributed.

- **Open/close:** F3 or DualSense Share + Circle.
- **Navigate:** D-pad or arrow keys.
- **Select:** Cross / A / Enter.
- **Back:** Circle / B / Backspace.

Trainer navigation now uses a bounded repeat policy: 70 ms debounce, 360 ms initial repeat delay, 115 ms repeat interval and 36 ms button pulse. The Share + Circle toggle is edge-triggered and captured until release to prevent duplicate toggles.

**Verification scope:** 9 source-level trainer tests passed (5 Native, 2 VODKA, 2 Tequila). The installed Menyoo DLL hash was checked and the VODKA/Tequila loader path was verified. The launcher startup smoke test passed. A sustained in-game session was not run for this release; actual trainer behavior during gameplay remains to be confirmed by the user after launching the game.

## Pipeline preparation and performance

VI prepares required shader pipelines before starting the game. The 1.2.7.14 launcher parses `PROGRESS n/total` output and displays both the count and percentage. The preparation window is dismissed before the game process is created, including the cached-preparation path.

The overlay does not claim a new gameplay FPS benchmark. Performance depends on the selected engine, game build, GPU driver, cache state, graphics settings and scene. No FPS guarantee is implied by the launcher update.

## DualSense speaker and controller support

The launcher exposes speaker output, speaker gain and police-scanner routing, plus supported haptics, lightbar, touchpad and adaptive-trigger controls. The 1.2.7.14 overlay forwards the corresponding settings to VODKA and Tequila as well as Native. Controller audio routing still depends on Windows detecting the DualSense playback endpoint; see the [DualSense speaker guide](docs/DualSense-speaker.md) for setup and troubleshooting.

## Compatible game files and personal data

Use your own compatible game files. The engine validates the supported image layout and required functions before selecting compatibility tables. A different or damaged layout may remain unsupported. The installer does not modify the game executable, saves or existing personal data. Keep compatible pipeline caches when updating; a changed game image or driver can require fresh preparation.

## Source, provenance and licenses

- `engine/` contains the Native engine source; `launcher/` contains launcher source.
- VODKA is based on the [VODKA project](https://github.com/skuza-oss/vodka); Tequila and LARP-derived components retain their upstream provenance and license notices.
- Original copyright, license and provenance notices remain in [engine/COPYING-NOTICES.txt](engine/COPYING-NOTICES.txt) and [launcher/COPYING-NOTICES.txt](launcher/COPYING-NOTICES.txt).
- The Native engine is licensed under [GPL-3.0-or-later](engine/LICENSE). Third-party libraries and optional trainer components retain their own licenses. Menyoo is distributed separately by its author.
- The 1.2.7.14 overlay manifest records engine hashes, launcher hashes, trainer integration details and test scope. See `vi-multi-engine-manifest.json` inside the overlay archive and the [release assets](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.14).

## Build the Native engine

Use Windows x64, Rust **1.98.1**, the **x86_64-pc-windows-msvc** target, Visual Studio C++ x64 tools, and the Windows SDK. The build uses the SDK **10.0.26100.0 x64** DXC and resource compiler. Set `DXC` to the installed compiler path and `VI_RC` to `rc.exe` if the resource compiler is outside the developer environment's path.

Run this from PowerShell in the repository root:

```powershell
$env:VI_BUILD_ID = '1.2.7.10'
.\Build-VI-Portable.ps1 -TargetDirectory C:\ViBuild\engine -TargetCpu x86-64-v3 -Offline
```

The Offline switch requires the Rust toolchain and locked Cargo dependencies to be cached already. Omit it only when fetching missing build dependencies is intended.

## Build the launchers

Run the launcher build in PowerShell with the Windows .NET Framework C# compiler, Windows desktop framework libraries and tracked assets available:

```powershell
.\launcher\Build-VI-Launchers.ps1 -Output C:\ViBuild\launcher
```

This produces `GTA-VI.exe`, `VI-Settings.exe` and `bin/VI-Runner.exe`. The 1.2.7.14 overlay contains the tested launcher and LARP engine binaries; it is distributed separately from the full Native runtime.

## Graphics checks and package validation

From the source root, run the graphics tests with the same toolchain used for the build:

```powershell
Push-Location engine
cargo test --release --offline --locked -p larp-gpu --lib
cargo test --release --offline --locked -p larp-shader
Pop-Location
.\Test-VI-Graphics.ps1 -PackageRoot C:\ViBuild\VI
```

`Validate-VI-OfflinePackage.ps1` verifies a full runtime package's manifest, file sizes, checksums and safe paths. The 1.2.7.14 overlay uses its own installer and manifest; it is not a replacement for the full offline runtime archive.

See [release notes](RELEASE-NOTES.md), the [launcher guide](launcher/Vi-README.md), and [GitHub Releases](https://github.com/vsajjadx/VI/releases) for version-specific instructions.

## Credits

VI retains upstream credits and source identity in its notice files and source metadata. Please preserve those notices when modifying, building or redistributing the project.
