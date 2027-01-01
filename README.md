# VI 1.2.7.29

VI is a single-engine DirectX 12 runtime for Windows x64. [Download the Windows package](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.29) or read the [release notes](https://github.com/vsajjadx/VI/blob/v1.2.7.29/RELEASE-NOTES.md).

## What's new in VI 1.2.7.29

- **210 visible optional mod options** (historical IDs through 211): 209 runnable candidates including one licensed-local PersianLingo route, 186 author downloads, 21 private offline routes and one built-in equivalent. QuicksilverVI #208 remains an incompatible author-only reference.
- PersianLingo v1.6 (#211): import an already activated, original fa_persian.asi in VI Settings > Mods > Import licensed Persian. VI stores a local SHA-256 integrity record and stages one ASI on the next launch. The original vendor license remains required. No separate vendor installer is needed for subsequent normal runs after the local import.
- The former free Persian localization #210 is retired and hidden; stale selections are ignored, the download route is removed, and the historical catalog rows are reserved for safe cleanup. #211 conflicts with Subtitles Plus #87.
- Three actual copied-save gameplay runs confirmed the locally licensed PersianLingo plugin, 575,031 translation entries, right-to-left menus and UI, Persian gameplay hints, FSR 2x, Menyoo 4.3.2, normal exit, and next-launch stage/remove/re-stage without reinstalling. Launcher and F1 catalog, conflict/queue tests passed. The dialogue database was not exhaustively played line by line.
- General bounded runner output drain prevents an exit hang when a game-owned helper inherits the output pipe; scoped Glass Car Screen cleanup is retained.

**The public ZIP contains VI and its integration, not the personalized paid PersianLingo file, an activation key, optional third-party mod payloads, or game files.** Obtain your own authorized activated plugin from [PersianLingo](https://persianlingo.ir/product/farsisaz-gta-vi/) and select it once using the local import button. Optional author routes use Python 3.11+ with Tkinter: open VI Settings > Mods > Download / Offline Mods, or run py -3 VI-Install-Mods.py --ids 121-209. Back up your saves and settings before upgrading.

## Rendering fixes

VI 1.2.7.19 updates the DX12 renderer and launcher. VI ignores legacy shader files in the parent bin folder. The launcher uses Low for inherited High or Low ray-traced local shadows to reduce flicker under moving vehicles. You can change this in the engine settings under Shadows & ray tracing. The new vehicle-body flicker report did not reproduce in 2,196 reviewed frames; no new speculative graphics changes were applied. See the release notes for test scope.

## Install

1. Extract the entire Windows ZIP into a writable folder. Keep the game files separate. Back up your saves, configuration and cache before upgrading.
2. Open `VI-Settings.exe`, choose the folder containing your own compatible game executable and `shaders.rpf`, then save. The tested game build is 1.0.2.1.
3. For a fresh install, run `VI-First-Run.cmd` once. Wait for the game world to load, then close with Alt+F4. This creates the local pipeline catalog. The first run can take several minutes. Skip this step if this VI installation already has a working `cache-vi` catalog.
4. Use `GTA-VI.exe` for normal play. The launcher checks and precompiles the catalog before starting. New scenes can still create new pipelines.

The download excludes game files, saves, personal settings, the optional trainer and machine-specific caches. For trainer installation, see `VI-Optional-Addons.txt` in the package.

## Controls

| Key | Action |
| --- | --- |
| F1 | Graphics, engine and Mods settings |
| F2 | Toggle frame generation |
| F3 | Toggle the optional VI Trainer with default VI bindings |
| F6 | First-person view |
| F10 | Cycle the performance monitor |

The compact monitor shows one FPS number at the top center. It uses the measured output rate while frame generation is active and the rendered rate when it is off. In VI-Settings.exe, choose Lemon in SDR for 2×, 3×, 4×, 5× or 6×. F2 remembers the multiplier. The default stays at FSR 2×. Generated frames do not increase the simulation rate.

With the default controller bindings use L2 + Create for settings, L1 + Create for the monitor and R1 + Create for first person. The frame generation shortcut starts disabled. Choose a combination in controller settings to enable it.

Startup options are grouped by topic. Choose the generator in Graphics > Frame generation, set memory budgets in Graphics > Performance, and adjust the DualSense speaker in Audio. Controls has separate Controller and Shortcuts tabs. Gameplay covers camera and weather, and Monitoring covers the FPS display. F1 shows live controls, including the compatible frame multipliers. Available controls depend on the hardware. Touchpad modes include map pan and pinch zoom, swipes and split click. See the release notes for hardware testing limits and game-specific options.

FARSI LICENCE : FARSI LICENCE :  F3JZK-6CTX-9EAR-L3N0

## Source

The [current build](https://github.com/vsajjadx/VI/tree/v1.2.7.29/sources/1.2.7.19) includes the engine, launcher, settings catalogs and build instructions. See [source identity](https://github.com/vsajjadx/VI/blob/v1.2.7.29/SOURCE-IDENTITY.json) for official executable hashes, [license](https://github.com/vsajjadx/VI/blob/v1.2.7.29/sources/1.2.7.19/engine/LICENSE) and [credits](https://github.com/vsajjadx/VI/blob/v1.2.7.29/sources/1.2.7.19/engine/NOTICE.md) for upstream terms. Older source snapshots remain for reference.
