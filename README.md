# VI 1.2.7.20

VI is a single-engine DirectX 12 runtime for Windows x64. [Download the Windows package](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.20) or read the [release notes](RELEASE-NOTES.md).

## What is new in VI 1.2.7.20

- Three pages in the launcher for 36 independently selectable optional mods, plus configurable controller shortcuts and conflict checks.
- Native MODS and PETS wheel support, optional HUD arrangement, phone app folder, enhanced save handling, weather, gyro settings and styling mods; FSR 2x worked with all 12 new mods running on a copied save.
- The release contains the exact tested VI engine and launcher binaries. The distribution is 1.2.7.20; the engine component retains its 1.2.7.19 identity.

**Optional mods are not redistributed.** The verified source installer can prepare 30 of the 36 options using the authors' original archives, with SHA-256 verification and local compatibility settings. Install Python 3.11+ and, from the extracted VI folder, run `py -3 VI-Install-Mods.py --ids 25-36` for the 12 newest mods or `py -3 VI-Install-Mods.py --ids all` for all automatically supported options. Manual-only mods 04, 12, 13, 20, 21 and 22 require their own author/local installation steps (including data generated from the player's own game where required). Do not enable an option until its full library is available. Existing installations with the complete locally prepared 36-mod library remain compatible. [Mod list, sources and limitations](sources/1.2.7.19/MODS.md).

## Rendering fixes

VI 1.2.7.19 updates the DX12 renderer and launcher. VI ignores legacy shader files in the parent bin folder. The launcher uses Low for inherited High or Low ray-traced local shadows to reduce flicker under moving vehicles. You can change this in the engine settings under Shadows & ray tracing. See the release notes for upgrade behavior and test scope.

## Install

1. Extract the entire Windows ZIP into a writable folder. Keep the game files separate. Back up your saves, configuration and cache before upgrading.
2. Open `VI-Settings.exe`, choose the folder containing your own compatible game executable and `shaders.rpf`, then save. The tested game build is 1.0.2.1.
3. For a fresh install, run `VI-First-Run.cmd` once. Wait for the game world to load, then close with Alt+F4. This creates the local pipeline catalog. The first run can take several minutes. Skip this step if this VI installation already has a working `cache-vi` catalog.
4. Use `GTA-VI.exe` for normal play. The launcher checks and precompiles the catalog before starting. New scenes can still create new pipelines.

The download excludes game files, saves, personal settings, the optional trainer and machine-specific caches. For trainer installation, see `VI-Optional-Addons.txt` in the package.

## Controls

| Key | Action |
| --- | --- |
| F1 | Graphics and engine settings |
| F2 | Toggle frame generation |
| F3 | Toggle the optional VI Trainer with default VI bindings |
| F6 | First-person view |
| F10 | Cycle the performance monitor |

The compact monitor shows one FPS number at the top center. It uses the measured output rate while frame generation is active and the rendered rate when it is off. In VI-Settings.exe, choose Lemon in SDR for 2×, 3×, 4×, 5× or 6×. F2 remembers the multiplier. The default stays at FSR 2×. Generated frames do not increase the simulation rate.

With the default controller bindings use L2 + Create for settings, L1 + Create for the monitor and R1 + Create for first person. The frame generation shortcut starts disabled. Choose a combination in controller settings to enable it.

Startup options are grouped by topic. Choose the generator in Graphics > Frame generation, set memory budgets in Graphics > Performance, and adjust the DualSense speaker in Audio. Controls has separate Controller and Shortcuts tabs. Gameplay covers camera and weather, and Monitoring covers the FPS display. F1 shows live controls, including the compatible frame multipliers. Available controls depend on the hardware. Touchpad modes include map pan and pinch zoom, swipes and split click. See the release notes for hardware testing limits and game-specific options.

## Source

The [current build](sources/1.2.7.19) includes the engine, launcher, settings catalogs and build instructions. See [source identity](SOURCE-IDENTITY.json) for official executable hashes, [license](sources/1.2.7.19/engine/LICENSE) and [credits](sources/1.2.7.19/engine/NOTICE.md) for upstream terms. Older source snapshots remain for reference.
