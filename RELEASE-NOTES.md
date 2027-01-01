# VI 1.2.7.37 for Windows x64

## Choose your download

- **Full PersianLingo bundle:** VI-1.2.7.37-Full-PersianLingo-Windows-x64.zip (179 files). Includes the unmodified PersianLingo v1.6 plugin, its integrity record, the pinned catalog and MIT-licensed VISE core2. Route #211 is automatically selected on a fresh or previously unselected profile. Existing explicit OFF choices and mod conflicts are respected. On a valid licensed computer ordinary launches require no separate installation. Vendor licensing remains intact.
- **Standard VI:** VI-1.2.7.37-Windows-x64.zip (97 files). Same tested core executables and optional licensed-local import support, without bundled PersianLingo or core2.

Compare each ZIP to its SHA-256 sidecar.

## What is new since 1.2.7.32

This update combines the five locally tested revisions since 1.2.7.32:

- Mods is a dedicated launcher tab with twelve categories and an All mods view, scoped search and status filters, counts, and preserved draft selections. The 210 visible catalog options are unchanged.
- The Turbo launcher pools visible mod rows, lazily creates advanced and native control editors, opens a compact direct Play preparation window, and saves settings without freezing the UI. Measured on the same test PC: Settings startup median 4.48 to 0.97 seconds; direct Play preparation-window appearance 1.70 seconds to 82 ms (not overall game startup). All integrity and precompile gates remain in place.
- Controls > Mouse & keyboard now includes the recommended PC key layout and a precision-mouse-only preset. Native sensitivity and ADS calibration, high-priority Raw Input, adaptive or unsmoothed response, keyboard prompts and direct 1:1 camera are supported. Existing legacy sensitivity remains selectable; no unsupported contextual driving hook is enabled.
- Fixed an actual mouse wheel regression in the engine: scrolling opens the normal radial selection and moves one sector in either direction. Left click confirms without a duplicate gameplay trigger; right click switches weapons/items tabs. Idle leaves it open. The actual Windows wheel input sequence was exercised in the game, including reverse scrolling, idle, clicking, reopening and manual Tab handoff.

All ten launcher regression suites passed on 1.2.7.36, including the PC calibration, reserved shortcuts and settings round-trip checks. Two isolated real game runs verified the adaptive and raw modes. The rebuilt 1.2.7.37 engine passed the wheel state-machine regression and a real copied-save run including wheel input, PersianLingo, F1 and Menyoo; the game exited with code 0. The 97 core files were verified by SHA-256, and all 16 original saves and existing settings were preserved. Engine base 1.2.7.19 was rebuilt with the mouse-wheel patch. The first launch after an engine change can take longer while the normal pipeline preparation runs. Not every mod interaction or physical mouse/controller was exhaustively tested.

## Installation

Extract into a writable folder, back up saves/settings, and use VI Settings to select your compatible game (tested with Xbox data 1.0.2.1). Run VI-First-Run.cmd for a fresh cache. The full bundle retains the original verified PersianLingo file; standard can import an officially activated copy. Existing 210 visible mods and optional author downloads/offline workflows are unchanged; retired #210 stays hidden.

No game archives, private saves, configuration, logs, activation installers, raw activation codes or audio/music recordings are supplied. The previous [v1.2.7.32 release](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.32) remains available.

[Mod list](https://github.com/vsajjadx/VI/blob/v1.2.7.37/sources/1.2.7.19/MODS.md) | [Source](https://github.com/vsajjadx/VI/tree/v1.2.7.37/sources/1.2.7.19) | [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.37/SOURCE-IDENTITY.json)
