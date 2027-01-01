# VI 1.2.7.37

VI is a single-engine DirectX 12 runtime for Windows x64.

- [Full PersianLingo Windows package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.37/VI-1.2.7.37-Full-PersianLingo-Windows-x64.zip)
- [Standard Windows package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.37/VI-1.2.7.37-Windows-x64.zip)
- [Release notes and SHA-256 files](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.37)

## What's new in VI 1.2.7.37

This update combines the five locally tested revisions since 1.2.7.32:

- Mods is a dedicated launcher tab with twelve categories and an All mods view, scoped search and status filters, counts, and preserved draft selections. The 210 visible catalog options are unchanged.
- The Turbo launcher pools visible mod rows, lazily creates advanced and native control editors, opens a compact direct Play preparation window, and saves settings without freezing the UI. Measured on the same test PC: Settings startup median 4.48 to 0.97 seconds; direct Play preparation-window appearance 1.70 seconds to 82 ms (not overall game startup). All integrity and precompile gates remain in place.
- Controls > Mouse & keyboard now includes the recommended PC key layout and a precision-mouse-only preset. Native sensitivity and ADS calibration, high-priority Raw Input, adaptive or unsmoothed response, keyboard prompts and direct 1:1 camera are supported. Existing legacy sensitivity remains selectable; no unsupported contextual driving hook is enabled.
- Fixed an actual mouse wheel regression in the engine: scrolling opens the normal radial selection and moves one sector in either direction. Left click confirms without a duplicate gameplay trigger; right click switches weapons/items tabs. Idle leaves it open. The actual Windows wheel input sequence was exercised in the game, including reverse scrolling, idle, clicking, reopening and manual Tab handoff.

All ten launcher regression suites passed on 1.2.7.36, including the PC calibration, reserved shortcuts and settings round-trip checks. Two isolated real game runs verified the adaptive and raw modes. The rebuilt 1.2.7.37 engine passed the wheel state-machine regression and a real copied-save run including wheel input, PersianLingo, F1 and Menyoo; the game exited with code 0. The 97 core files were verified by SHA-256, and all 16 original saves and existing settings were preserved. Engine base 1.2.7.19 was rebuilt with the mouse-wheel patch. The first launch after an engine change can take longer while the normal pipeline preparation runs. Not every mod interaction or physical mouse/controller was exhaustively tested.

## Full PersianLingo integration (since VI 1.2.7.32)

The launcher now recovers damaged JSON settings while preserving the exact original bytes, prevents cross-process startup/settings races, blocks all settings pages during preparation or import, and safely marshals background scan results only to a living window. Failed save exports no longer leave a visible partial ZIP, failed rollback preserves recovery folders, and trainer imports share the runtime mutex. A new regression suite reproduces the previously failing cases. The 1.2.7.31 licensed-local import fixes (shared lock, atomic integrity record and nonblocking UI) are also included.

All ten launcher regression suites passed, including nine new stability checks, plus six licensed-import checks. VI Settings was actually opened three times, all nine tabs and Save were exercised, and all exits succeeded. In a copied-save run with every mod and Trainer OFF, the game reached the world, F1 and pause opened, FSR 2x worked and the game exited with code 0. A separate 1.2.7.31 copied-save run confirmed PersianLingo's 575,031-entry dictionary, Persian menus, Menyoo and selected mods with a normal exit. All 16 original save files and local settings were preserved. The engine remains 1.2.7.19; 1,649 engine tests passed during the preceding checkup. Not every mod interaction, graphics driver or story dialogue was exhaustively tested.

## Full PersianLingo integration (since VI 1.2.7.30)

The complete PersianLingo bundle now automatically selects the verified PersianLingo v1.6 route (#211) on a fresh or previously unselected profile. No manual toggle or repeated external installer is needed on a valid licensed computer. Explicit OFF, conflicting subtitle plugins and isolated profiles are preserved. Standard VI has no bundle marker and does not automatically enable the optional route. Vendor licensing remains unchanged.

The exact bundled file, pinned local catalog and MIT-licensed VISE core2 runtime are included only in the full ZIP. Both archives ship the same tested VI executables. The original free route #210 remains retired. The Mods browser has 210 visible options. Choose the full ZIP if you want the Persian integration ready for use.

An actual copied-save run starting with no selected mods confirmed that #211 was applied automatically, the 575,031-entry dictionary and font loaded, Persian menus and gameplay text appeared, FSR 2x and Menyoo 4.3.2 worked, and title exit was normal. All 16 original saves remained unchanged; launcher, catalog, conflict and queue tests also passed. License operation on independent systems and every story dialogue were not exhaustively tested.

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

The [current build](https://github.com/vsajjadx/VI/tree/v1.2.7.30/sources/1.2.7.19) includes the engine, launcher, settings catalogs and build instructions. See [source identity](https://github.com/vsajjadx/VI/blob/v1.2.7.30/SOURCE-IDENTITY.json) for official executable hashes, [license](https://github.com/vsajjadx/VI/blob/v1.2.7.30/sources/1.2.7.19/engine/LICENSE) and [credits](https://github.com/vsajjadx/VI/blob/v1.2.7.30/sources/1.2.7.19/engine/NOTICE.md) for upstream terms. Older source snapshots remain for reference.
