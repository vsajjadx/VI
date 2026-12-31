# VI 1.2.7.21

VI is a single-engine DirectX 12 runtime for Windows x64. [Download the Windows package](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.21) or read the [release notes](RELEASE-NOTES.md).

## What is new in VI 1.2.7.21

- Five pages in VI Settings for 60 independently selectable optional mods, with configurable controller shortcuts, conflict guards, and isolated VISE 0.7.1 / 1.2.2 sessions.
- 24 additional mod routes since the 36-option release: GPS, interiors, jobs, camping, races, trunk, water, ATMs, console, impulse triggers, delivery, physique, district logos, outfit preview, HUD, route history, photo export, clock, offshore exploration, native settings, smoke and exhaust.
- Extended live QA: all twelve fifth-page mods loaded together with zero initialization failures; tested actual tire smoke, exhaust flames, in-game delivery pickup, route history, HUD and clock. Fixed the Ctrl+F7 camera conflict and repeated controller chord edges. All 317 engine input tests and the three launcher suites passed; actual physical Xbox trigger motors and every extended activity were not exhaustively verified.
- The release includes the exact tested engine and launcher binaries. The distribution is 1.2.7.21; the engine component retains its 1.2.7.19 identity.

**Optional third-party mods are not redistributed with VI.** Python 3.11+: run **py -3 VI-Install-Mods.py --ids 37-60** for the newer supported options or **py -3 VI-Install-Mods.py --ids all** for all 52 automatically reproducible options. The installer checks the authors' pinned archives or selected member hashes and does not download omitted audio members from selective archives. Six earlier options require external/manual preparation (04, 12, 13, 20, 21, 22); two local-only adapted builds (55 and 58) are not reproduced by the public installer. Do not enable options until their verified local library is available. Existing verified 36- and 48-option catalogs can be upgraded safely; back up your installation first. [Mod list, sources and compatibility limits](sources/1.2.7.19/MODS.md).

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
