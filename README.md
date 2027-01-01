# VI 1.2.7.27

VI is a single-engine DirectX 12 runtime for Windows x64. [Download the Windows package](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.27) or read the [release notes](https://github.com/vsajjadx/VI/blob/v1.2.7.27/RELEASE-NOTES.md).

## What's new in VI 1.2.7.27

- **209 optional mod catalog options:** 208 runnable routes (186 author downloads, 21 verified private offline routes, one native equivalent); one incompatible author-only reference is blocked. 89 additions since 1.2.7.26.
- Redesigned Mods browser in VI Settings with categories, search, status, dependencies and conflict checks, plus in-game F1 > Mods with safe next-launch activation/deactivation. New routes default Off.
- 24 isolated gameplay runs; 88 added runnable routes passed startup and normal exit after corrective retests. 473 engine tests and all 209 launcher routes/queue checks passed.
- Glass Car Screen ADB process lock and Load Where Saved black-screen startup fixed; NoCompileBar uses VI's native behavior. Ofhorse summon, mounting, steering and dismount verified with local stock assets.
- VI Interiors 147 Homes and Shops generated 216 local packs; 215 unique interiors registered on restart. No new geographic land is included.
- QuicksilverVI (#208) is incompatible with VI/Suspect Native and activation is blocked. Vice Rewind has partial compatibility. Full activity-specific coverage is not exhaustive.

**Optional third-party mods are not redistributed with VI.** Python 3.11+: open VI Settings > Mods > Download / Offline Mods, or use `py -3 VI-Install-Mods.py --ids 121-209` to select new routes. Offline routes require matching private local packs; #208 is reference-only; #172 is already-native. Do not enable conflicting combinations. [Mod list, sources and compatibility limits](https://github.com/vsajjadx/VI/blob/v1.2.7.27/sources/1.2.7.19/MODS.md). Back up your saves and settings before upgrading.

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

## Source

The [current build](https://github.com/vsajjadx/VI/tree/v1.2.7.27/sources/1.2.7.19) includes the engine, launcher, settings catalogs and build instructions. See [source identity](https://github.com/vsajjadx/VI/blob/v1.2.7.27/SOURCE-IDENTITY.json) for official executable hashes, [license](https://github.com/vsajjadx/VI/blob/v1.2.7.27/sources/1.2.7.19/engine/LICENSE) and [credits](https://github.com/vsajjadx/VI/blob/v1.2.7.27/sources/1.2.7.19/engine/NOTICE.md) for upstream terms. Older source snapshots remain for reference.
