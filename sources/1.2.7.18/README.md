# VI 1.2.7.18 for Windows x64

VI uses one DirectX 12 engine. Start from the 1.2.7.18 runtime package, which supplies the vendor DLLs and licenses. Run VI-First-Run.cmd on a fresh installation to build the local pipeline catalog. The launcher checks the catalog and completes the full precompile before starting play. Back up the cache before driver or hardware changes.

Build the replacement binaries with PowerShell 7 using ./Build-VI.ps1. Install the Rust toolchain pinned by engine/rust-toolchain.toml, Visual Studio C++ Build Tools, the Windows SDK and the .NET Framework compiler. The output directory contains replacement binaries and settings catalogs. Rebuild the package hashes when distributing an update. Game files, saves, user configuration and caches are excluded.

## Changes on 2026-12-30

This revision combines the VI launcher, settings, trainer controls and Lemon FG from the previous VI source with the Suspect Classic engine from release v3.0.1 (underlying crate version 3.0.0). Modifications include local version recognition for 1.0.2.1, controls, VI rendering and monitoring UI, startup and quiet-play behavior, frame generation, and driver profile naming. See engine/LICENSE and engine/NOTICE.md. Preserve these notices and supply corresponding source when redistributing. Rust package names and environment variable names retain upstream identifiers for compatibility.

Use F1 for the graphics menu, F2 for frame generation, F3 for the optional trainer, F6 for first person and F10 for monitoring. Select Lemon in the launcher before starting if required. Lemon 3x through 6x were tested in SDR. This update restores controller shortcuts, gesture handling and Bluetooth speaker encoding with the bundled Opus 1.5.2 sources. See engine/third-party/opus-1.5.2/COPYING.

## Packaging

Use the official ZIP as the source of the vendor runtimes. Extract it, then run the following from the repository root with Python 3.11 or newer and PowerShell 7.

```powershell
./sources/1.2.7.18/Build-VI.ps1 -Output ./built
python .github/package-full.py ./VI ./dist --built ./built
```

The packaging script verifies runtime inputs before replacing the four application executables and updating the manifests. A rebuild may differ from the published binaries. The archived installed-files.json records the original installation inventory. The public ZIP supplies portable documentation and a first-run helper and has its own engine-files.sha256.json.
