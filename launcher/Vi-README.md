# Vi 1.2.6.4

## Start and configure

Open GTA-VI.exe to prepare and start the game. Open VI-Settings.exe to change startup settings. The current prepared native route uses 1920 x 1080 output.

Keep the preparation window open until it finishes. The launcher checks both pipeline completion and completed disk writes before handing control to the game. A successful worker exit by itself is not treated as complete preparation.

## In-game controls

- F1 opens the native settings menu.
- F2 toggles the configured frame generation mode.
- F3 toggles mouse capture.
- F6 switches the first-person camera.
- F10 controls the performance display.

The native settings menu can save changes made while playing. Close the game before changing startup settings in the separate settings window.

## Mouse wheel

With **Vi weapon wheel** selected in Settings:

| Input | Action |
| --- | --- |
| Scroll up or down | Open the weapon wheel and select a sector |
| Left click | Confirm the selection |
| Right click | Cycle items in the selected sector |
| Middle click | Use the wheel's RB action |

Idle time never confirms or closes the wheel. A manual LB or pause binding, F1, a title menu, focus loss, cursor release, or current controller input ends the scroll-controlled gesture. A held manual LB key continues its normal action.

**Native bindings** sends short presses for the configured WheelUp and WheelDown actions. Its behavior follows your saved bindings.

Settings provides four binding slots per action and can capture scrolling directly. New profiles and **Restore defaults** assign Tab, C, WheelUp, and WheelDown to LB. Existing custom mappings are preserved. Wheel direction and middle click are separate inputs.

## Experimental Async Compute

The default eight recording threads retain the previous scheduling mode. To try the real compute queue, select five recording threads, Asynchronous compute On, Host compute queue Compute (experimental), and Compute wait optimization On (optimized). The command-list gate is mandatory and incompatible layouts retain their direct path. Restart after changing these options. Direct is the comparison/fallback, and the GPU pass profiling switch is off by default. See RELEASE-NOTES.md for measurements and limits.

## Settings and personal data

The launcher preferences are stored in vi-launcher.json. Native title settings are stored in data/7952987A/settings.ini, and the launcher preserves the current native choices when migrating an existing installation. VI-Selected-Profile.ini is a starting template for an installation without native settings; it does not replace an existing settings.ini during migration.

Keyboard and mouse bindings use data/vi-bindings.ini. Additional controls use data/vi-controls.ini. Keep the data directory when replacing launcher or engine files.

The existing shader and pipeline cache is reused when compatible. The prepared native cache directory is cache-native beside the selected cache location. Keep existing caches intact when updating.

## Package and validation

The runtime is bin/VI-Engine.exe and the process supervisor is bin/VI-Runner.exe. The package includes the required offline graphics dependencies and the approved 156 shader replacement files. Keep the complete package together; the launcher checks its file inventory before starting.

The offline engine build, 26 targeted native regression tests and 27 launcher checks passed. Earlier hardware residency validation also passed. See the current release notes for exact runtime observations and limits.

New internal options use the VI_ prefix. Existing settings with earlier option names are read through a dedicated compatibility boundary; an explicitly saved VI_ option takes priority.

## Notices

COPYING-NOTICES.txt preserves the original license, copyright, contributor and third-party notices. Original authors and factual source references remain credited there. Optional add-ons are described in VI-Optional-Addons.txt.

## Engine runtime

**Auto** is the default in **System → Game Profile → Engine runtime**. It uses
**Current Vi** unless a single NVIDIA adapter reports DXR below 1.1 and the
current engine requires inline ray queries. In that case both Play and Prepare
choose **GTX**, which runs Vi 1.2.3.1 Full NVIDIA (Strict Pipeline Preparation). Save management follows the engine
chosen for Play. Manual runtime overrides remain available in System.

Vi Settings and the preparation window show the GPU model and dedicated video memory.

The older engine uses Series S with separate settings, save data and shader cache.
It is bundled under `bin/runtimes/vi-1.2.3.1`. The launcher checks its original
manifest before use and waits for its strict preparation receipt. Ability to
complete preparation and render on a given driver still depends on the shaders
used by that run.

[Official Vi v1.2.3.1 release, archive, and source](https://github.com/vsajjadx/VI/releases/tag/v1.2.3.1)
