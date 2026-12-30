# VI 1.2.7.9

## Start and configure

Open GTA-VI.exe to prepare and start the game. Open VI-Settings.exe to change startup settings. The prepared native profile uses 1920 × 1080 output.

Keep the preparation window open until it finishes. The launcher checks both pipeline completion and completed disk writes before handing control to the game. Wait for the game window to open.

## Compatible game files

Both Current VI and GTX can now recognize compatible **Xbox Series 1.0.2.1** files with different BLAKE3 hashes. Choose your usual `game_scarlett_master.exe` in VI Settings. No manual hash entry or file modification is needed. The engines check the image layout and the required functions before selecting their tables. The actual file identity still separates caches. A new copy may need fresh pipeline preparation.

A genuinely different layout or missing required code remains unsupported. A damaged VI runtime or trainer still fails its own integrity check. The GTX engine continues to use Series S and strict pipeline preparation. Optional features such as keyboard driving and camera auto-centering still require a separately verified game build.

## In-game controls

| Action | Keyboard | DualSense |
| --- | --- | --- |
| Open settings | F1 | Hold L2 and press Create (Share) |
| Toggle the configured frame generation mode | F2 | Use the F1 settings menu |
| Toggle mouse capture | F3 | — |
| Switch first-person camera | F6 | Hold R1 and press Create (Share) |
| Control the performance display | F9 or F10 to cycle | Hold L1 and press Create (Share) to show or hide |
| Open or close VI Trainer when enabled | F7 | Hold R1 and press D-pad Down |

Close the game before changing startup settings in the separate settings window. Use **Circle** to close the F1 menu.

## DualSense speaker

In **Current VI**, open **VI-Settings.exe → Graphics → Frame generation → DualSense speaker**. Choose **Speaker output**, **Speaker volume** and **Police scanner on speaker**, then select **Save** or **Play**. Speaker controls work with frame generation off.

During play, press **F1** or **L2 + Create**. The three speaker rows follow the frame generation controls. Press **Enter** or **Cross** to edit a row, then use **Left** or **Right**. Changes apply immediately and the launcher reads them on the next start. When the speaker is quiet, adjusting the volume plays a short preview. An incoming game sound takes priority.

Both switches start **On**. The default volume is **0 dB**, adjustable from **−30 to +24 dB** in 1 dB steps. Increase the level gradually for quiet phone tones. VI adjusts the audio signal and the controller’s speaker volume together and limits loud peaks. Vibration and the main Windows mix keep their own levels.

Pair the controller in Windows for Bluetooth, or use a USB data cable and enable the controller’s four-channel playback device. Keep your usual speakers or headphones selected as the Windows default.

While a DualSense is connected, supported phone effects stay on the controller. Turning its speaker off, inserting a headset into the controller or losing the audio link mutes those effects. Disconnect the last DualSense to hear them through the main output. The police scanner follows the same rule when enabled. Switch **Police scanner on speaker** off for the normal mix. Positional police sounds stay in the game world either way.

The launcher saves speaker settings alongside your other preferences. F1 writes changes to `data/vi-live-settings.txt`. A profile with the original −6 dB default moves to 0 dB once. You can choose −6 dB again. Volume changes keep the audio stream open. Bluetooth playback resumes after silence and retains the selected volume through rumble and trigger updates.

In-game testing confirmed Bluetooth volume changes while F1 stayed open and DualSense navigation in VI Trainer. USB controls and routing were checked in software. A listening test on a physical USB controller is still pending. See the [speaker guide](https://github.com/vsajjadx/VI/blob/v1.2.7.9/docs/DualSense-speaker.md) for troubleshooting.

## Mouse wheel

Select **VI weapon wheel** in Settings to use these controls.

| Input | Action |
| --- | --- |
| Scroll up or down | Open the weapon wheel and select a sector |
| Left click | Confirm the selection |
| Right click | Cycle items in the selected sector |
| Middle click | Use the wheel's RB action |

Idle time never confirms or closes the wheel. A manual LB or pause binding, F1, a title menu, focus loss, cursor release, or current controller input ends the scroll-controlled gesture. A held manual LB key continues its normal action.

**Native bindings** sends short presses for the configured WheelUp and WheelDown actions. Its behavior follows your saved bindings.

Settings provides four binding slots per action and can capture scrolling directly. New profiles and **Restore defaults** assign Tab, C, WheelUp, and WheelDown to LB. Existing custom mappings are preserved. Wheel direction and middle click are separate inputs.

## Native renderer

Current VI uses its own native scheduler. The settings window shows options supported by the selected engine. Profile and performance settings are applied at the next launch where the setting requires it.

## Settings and personal data

The launcher preferences are stored in vi-launcher.json. Native title settings are stored in data/7952987A/settings.ini, and the launcher preserves the current native choices when migrating an existing installation. The launcher uses `VI-Selected-Profile.ini` as a starting template only when native settings are absent.

Keyboard and mouse bindings use data/vi-bindings.ini. Additional controls use data/vi-controls.ini. Keep the data directory when replacing launcher or engine files.

The existing shader and pipeline cache is reused when compatible. The prepared native cache directory is cache-native-v2 beside the selected cache location. Keep existing caches intact when updating.

## Package and validation

The runtime is bin/VI-Engine.exe and the process supervisor is bin/VI-Runner.exe. The package includes the required offline graphics dependencies and the 163 primary shader replacement files. Keep the complete package together. The launcher checks its file inventory before starting.

Runtime and package test results are recorded in runtime-verification.json.

New internal options use the VI_ prefix. The launcher can read older option names and gives priority to explicitly saved `VI_` options.

## Notices

COPYING-NOTICES.txt preserves the original license, copyright, contributor and third-party notices. Original authors and factual source references remain credited there. Optional add-ons are described in VI-Optional-Addons.txt.

## Engine runtime

**Auto** is the default in **System → Game Profile → Engine runtime**. It uses
**Current VI** unless a single NVIDIA adapter reports DXR below 1.1 and the
current engine requires inline ray queries. In that case both Play and Prepare
choose **GTX**, which runs VI 1.2.3.1 Full NVIDIA (Strict Pipeline Preparation). Save management follows the engine
chosen for Play. Manual runtime overrides remain available in System.

VI Settings and the preparation window show the GPU model and dedicated video memory.

The older engine uses Series S with separate settings, save data and shader cache.
It is bundled under `bin/runtimes/vi-1.2.3.1`. The launcher checks the supplied compatibility
manifest before use and waits for its strict preparation receipt. Ability to
complete preparation and render on a given driver still depends on the shaders
used by that run.

The GTX source for this release is in `Vi-Legacy-Source-1.2.3.1-VI-compat.zip`.

[Original VI v1.2.3.1 baseline](https://github.com/vsajjadx/VI/releases/tag/v1.2.3.1)

## VI Trainer

Open **VI-Settings.exe → VI Trainer** with **Current VI** selected. Download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original `Menyoo-DX12-v4.1.0-Windows-x64.zip` without extracting it. Set **Trainer ON** or **Trainer OFF**, then select **Save** or **Play**. Both launcher shortcuts use this setting.

| Action | Controller | Keyboard |
| --- | --- | --- |
| Open or close | Hold R1 / RB and press D-pad Down | F7 |
| Navigate | D-pad | Arrow keys |
| Select | Cross / A | Enter |
| Go back | Circle / B | Backspace |

Keep the game in the foreground and close F1 before opening the trainer. With the default bindings, VI reads the shortcut once per press and passes DualSense navigation to the trainer through Windows Raw Input. The trainer filters menu controls before they reach gameplay. Mouse support follows the trainer settings.

The launcher keeps two backups in `bin/menyooStuff/`.

- `vi-trainer-original-v1.ini.bak` holds the settings from before VI applied its colors and disabled the startup notification. English installations use the VI Trainer language pack. VI preserves other selected languages. To restore the original appearance, close the game and copy this backup over `menyooConfig.ini`. Keep the backup in place.
- `vi-trainer-toggle-v1.ini.bak` records the settings before VI takes over the default controller shortcut. The launcher disables the duplicate toggle in the trainer to prevent one press from opening and closing the menu. It leaves custom shortcuts and previously disabled bindings alone. If you rebind the shortcut, the trainer handles the new binding on the next launch.

The optional single-player trainer is [distributed separately by joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI verifies the archive and installed trainer locally. Import works offline and installs no online co-op module. VI skips the trainer during pipeline preparation, in GTX compatibility mode, if verification fails or if other DLL or ASI plug-ins share the mods folder.
