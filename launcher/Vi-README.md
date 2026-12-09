# Vi

## Start and configure
Open GTA-VI.exe to prepare and start the game. Open VI-Settings.exe to change startup settings. The current prepared native build uses 1920 x 1080 output.

Keep the preparation window open until it finishes. The launcher checks both pipeline completion and completed disk writes before handing control to the game. A successful worker exit by itself is not treated as complete preparation.

## In-game controls
- F1 opens the native settings menu.
- F2 toggles the configured frame generation mode.
- F3 toggles mouse capture.
- F6 switches the first-person camera.
- F10 controls the performance display.

The native settings menu can save changes made while playing. Close the game before changing startup settings in the separate settings window.

## Settings and personal data
The launcher preferences are stored in vi-launcher.json. Native title settings are stored in data/7952987A/settings.ini, and the launcher preserves the current native choices when migrating an existing installation. VI-Selected-Profile.ini is a starting template for an installation without native settings; it does not replace an existing settings.ini during migration.

Keyboard and mouse bindings use data/vi-bindings.ini. Additional controls use data/vi-controls.ini. Keep the data directory when replacing launcher or engine files.

The existing shader and pipeline cache is reused. The prepared native cache directory is cache-native beside the selected cache location. The installation migration preserves the existing compatible cache rather than deleting it or forcing a new full preparation.

## Package contents
The runtime is bin/VI-Engine.exe and the process supervisor is bin/VI-Runner.exe. The prepared package contains the required offline graphics dependencies and 156 shader replacement files. Keep the complete package together; the launcher checks its file inventory before starting.

New internal options use the VI_ prefix. Existing settings with earlier option names are read through a dedicated compatibility boundary; an explicitly saved VI_ option takes priority.

## Notices
COPYING-NOTICES.txt preserves the original license, copyright, contributor and third-party notices. Original authors and factual source references remain credited there. Optional add-ons are described in VI-Optional-Addons.txt.
