# VI 1.2.7.19 for Windows x64

VI uses one DirectX 12 engine. Start from the 1.2.7.19 runtime package, which supplies the vendor DLLs and licenses. Run VI-First-Run.cmd on a fresh installation to build the local pipeline catalog. The launcher checks the catalog and completes the full precompile before starting play. Back up the cache before driver or hardware changes.

Build the replacement binaries with PowerShell 7 using ./Build-VI.ps1. Install the Rust toolchain pinned by engine/rust-toolchain.toml, Visual Studio C++ Build Tools, the Windows SDK and the .NET Framework compiler. The output directory contains replacement binaries and settings catalogs. Rebuild the package hashes when distributing an update. Game files, saves, user configuration and caches are excluded.

## Release components

The launcher and distribution are 1.2.7.19. The matching DX12 renderer adds a single measured FPS readout and native F1 settings for the portable launcher. Choose the generator in Graphics > Frame generation before launching VI. Use F1 to select a compatible live multiplier. Startup settings are grouped under Graphics, Controls, Audio, Gameplay and Monitoring. Advanced overrides take precedence over the controls above them. The launcher and first-run helper isolate shader overrides by engine. The launcher seeds a Low local RT shadow preference for inherited High or Low settings. Run launcher/launcher/tests/Test-ViParity.ps1 and launcher/launcher/tests/Test-NativeV2.ps1 to verify launcher behavior.

## Changes on 2026-12-30

This revision combines the VI launcher, settings, trainer controls and Lemon FG from the previous VI source with the Suspect Classic engine from release v3.0.1 (underlying crate version 3.0.0). Modifications include local version recognition for 1.0.2.1, controls, VI rendering and monitoring UI, startup and quiet-play behavior, frame generation, and driver profile naming. See engine/LICENSE and engine/NOTICE.md. Preserve these notices and supply corresponding source when redistributing. Rust package names and environment variable names retain upstream identifiers for compatibility.

Use F1 for the graphics menu, F2 for frame generation, F3 for the optional trainer, F6 for first person and F10 for monitoring. Select Lemon in the launcher before starting if required. Lemon 3x through 6x were tested in SDR. This update restores controller shortcuts, gesture handling and Bluetooth speaker encoding with the bundled Opus 1.5.2 sources. See engine/third-party/opus-1.5.2/COPYING.

## Packaging

Use the official ZIP as the source of the vendor runtimes. Extract it, then run the following from the repository root with Python 3.11 or newer and PowerShell 7.

```powershell
./sources/1.2.7.19/Build-VI.ps1 -Output ./built
python .github/package-full.py ./VI ./dist --built ./built
```

The packaging script verifies runtime inputs before replacing the four application executables and updating the manifests. A rebuild may differ from the published binaries. The archived installed-files.json records the original installation inventory. The public ZIP supplies portable documentation and a first-run helper and has its own engine-files.sha256.json.

## PC precision controls (launcher 1.2.7.36)

Settings > Controls > Mouse & keyboard contains two one-click choices. Recommended PC controls installs a conflict-free VI layout (WASD movement, Shift sprint, Space jump, F vehicle entry, E context interaction, Tab wheel and mouse aim/fire). Precision mouse only preserves your existing keyboard layout. Both set 55% look and 70% aimed sensitivity, a starting point that can be tuned for mouse DPI. Precision / adaptive uses the engine's existing high-priority Raw Input thread and adaptive anti-judder; Raw / no smoothing uses the same native calibration with smoothing disabled. Existing profiles remain in Legacy compatibility until selected. F1/F3 and other VI function keys stay reserved. Mouse buttons remain vehicle throttle/brake for title 1.0.2.1; the engine reports the contextual keyboard-driving hook unsupported on this build. Save or Play applies the selection on the next game process.

## Mouse wheel fix (launcher 1.2.7.37)

The VI weapon wheel selection now reaches the game's standard controller radial menu even on builds without native action hooks. A scroll detent opens the menu and moves it one sector; opposite direction moves back; idle keeps it open. Left click closes and confirms while suppressing the same click's gameplay trigger. Right click switches weapon/items tabs. Tab returns control to the manual wheel. The existing map and partial trigger routes remain separate, and a focus or controller handoff clears held state. The engine was rebuilt from this source and the complete sequence was verified in actual gameplay with an isolated save.
