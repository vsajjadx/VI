# VI 1.2.7.25

VI is a single-engine DirectX 12 runtime for Windows x64. [Download the Windows package](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.25) or read the [release notes](RELEASE-NOTES.md).

## What is new in VI 1.2.7.25

- Nine Mods pages with **108 independently selectable optional routes**, controller shortcuts, conflict guards and isolated VISE 0.7.1 / 1.2.2 sessions.
- 24 new routes since 1.2.7.22: boats, scooter jobs, subtitles, burnout smoke, wardrobe, camera, golf, yachts, waiting, tattoo studios, fuel, trunk storage, traffic, trailer storage, bag merging, food delivery, mobile mechanic, vehicle sales, doors, shopping, driver jobs, photo studio, accessories and aircraft hangars.
- Mod Manager in VI Settings > Mods > Download / Offline Mods; 93 direct author-source routes, including Trainer 4.3.2, and 15 private offline routes. Verified earlier catalogs and private packs can be upgraded or imported with exact member hashes.
- Actual gameplay QA across compatible groups; 317 engine input tests, all three launcher suites, 108 switches/108 bindings, and 14 Photo Studio source tests passed. Full activity-specific behavior has not been exhaustively verified; see MODS.md.
- Exact tested VI engine and launcher binaries; distribution 1.2.7.25, engine component 1.2.7.19.

**Optional third-party mods are not redistributed with VI.** Python 3.11+: use the Mod Manager or run **py -3 VI-Install-Mods.py --ids 97-108** for newer routes (offline routes require matching private packs), or **py -3 VI-Install-Mods.py --ids all** to select all routes. The installer checks authors' pinned archives and individual member hashes. Private offline routes: 13, 21, 22, 55, 58, 65, 73, 74, 78, 81, 91, 92, 101, 102, 106. No private mod packs are included. Back up your installation before upgrading the mod library. [Mod list, sources and compatibility limits](sources/1.2.7.19/MODS.md).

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
