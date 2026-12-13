# DualSense speaker and VI Trainer in VI 1.2.7.9

Current VI can send supported game sounds, including phone effects and the optional police scanner, to the speaker built into a DualSense. The speaker works independently of VI Trainer, frame generation and USB vibration. The GTX 1.2.3.1 compatibility engine does not include these controls.

## Connect the controller

Keep your usual speakers or headphones selected as the default Windows output.

- **Bluetooth** — Pair your DualSense in Windows. VI sends audio through the controller’s HID connection. Windows does not need a Bluetooth playback device for the controller.
- **USB** — Use a data cable and enable the DualSense four-channel playback device in Windows. VI sends speaker audio on the front pair and vibration on the rear pair. If several wired DualSense controllers are connected, disconnect the others so VI can identify a single USB destination.

## Adjust the sound

In **VI-Settings.exe → Graphics → Frame generation**, find **DualSense speaker** directly below the frame generation controls. Select **Save** or **Play** to use your choices.

| Launcher control | In-game F1 row | Default | Saved key |
| --- | --- | --- | --- |
| Speaker output | DualSense speaker | On | `VI_DS_SPEAKER` |
| Speaker volume | Speaker volume | 0 dB | `VI_DS_SPEAKER_GAIN_DB` |
| Police scanner on speaker | Police scanner on speaker | On | `VI_DS_SPEAKER_RADIO` |

Press **F1** or hold **L2** and press **Create** (Share) in game. On the first page, move to a speaker row just below the frame generation method and multiplier. Press **Enter** or **Cross**, then use **Left** or **Right**. Changes apply immediately while the menu stays open. **Circle** closes the menu.

Volume ranges from **−30 to +24 dB** in 1 dB steps. Start at 0 dB and raise it gradually for quiet cues. When you change the volume in F1 and the controller speaker is quiet, VI plays a 95 ms preview tone through the controller. An incoming game sound stops the preview. Changing other settings or opening the menu alone does not play a tone.

F1 saves these values in `data/vi-live-settings.txt`. The launcher reads the latest changes when it opens. The switches use `1` for on and `0` for off. The volume uses an integer such as `9` or `-6`. Older profiles with the original −6 dB default move to 0 dB once. You can select −6 dB again.

## Where sounds play

| State | Supported controller effects |
| --- | --- |
| DualSense connected and ready | Built-in controller speaker |
| Speaker off, headset connected to the controller, or speaker link unavailable | Muted while the controller stays connected |
| Last DualSense disconnected | Main game mix |

**Police scanner on speaker** applies these rules to the scanner voice. Switch it off to keep that voice in the main mix. Positional sounds from nearby police vehicles remain in the world. The speaker volume does not change Windows volume, controller vibration or other game audio.

## Check playback

1. Confirm that the launcher selected **Current VI** and that **Speaker output** is on. Unplug any headset from the controller.
2. Open F1 and adjust **Speaker volume** during a quiet moment. Listen for the short preview. Close F1, open the in-game phone and move between icons to check game audio separately.
3. If the speaker stays quiet, check the connection requirements above. A DualSense that remains connected still reserves these effects. Disconnect it to check the normal game mix.

In logs with informational messages enabled, `controller speaker route changed` identifies the selected output. `DualSense Bluetooth game audio sent` and `DualSense Bluetooth volume preview sent` identify separate kinds of successful writes. The packet count includes the initial probe and trailing silence. The fields `peak` and `output_peak` show the input and processed signal before encoding. The fields `gain_db` and `hw` show the requested level and the controller volume step. A successful write or a route echo cannot establish what was audible in the room.

## What changes during playback

VI checks the Series 1.0.2.1 mixer at runtime and keeps controller audio separate from the vibration channels. The game files on disk stay unchanged. Both USB and Bluetooth combine the speaker channels into mono and limit loud peaks to 0.84 before playback or encoding. Gain recovers gradually after loud sounds.

VI shares the adjustment between the controller’s hardware volume and the digital signal. A change that crosses a hardware step sends a volume-only command without reopening the audio stream. Intermediate steps adjust the signal directly. The dB setting is nominal and does not measure sound pressure. A failed volume write retries with the most recent setting.

For Bluetooth, a separate thread encodes audio with Opus. After silence, VI selects the speaker again and sends a quiet packet before the first sound. During rumble and adaptive trigger updates it retains the speaker settings. A temporary failure with no bytes sent can retry a fresh audio packet once. VI discards stale retries and avoids replaying partial writes. Muting the speaker, inserting a headset or losing the connection cancels queued playback.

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

## Verification

A listening test confirmed that the volume changed over Bluetooth while F1 stayed open. In-game testing also confirmed DualSense navigation in VI Trainer. USB controls and routing were checked in software. A listening test with a physical USB controller is still pending.

The automated suite passed 1,011 tests and marked 38 as ignored. Three isolated tests from that group passed separately. The continuous audio test used one simulated Bluetooth connection and a constant sine wave. It checked the actual outgoing volume commands and decoded the right channel from the Opus packets.

| Selected level | Hardware step | Decoded RMS |
| --- | --- | --- |
| +9 dB | 93 | 0.0888 |
| +15 dB | 96 | 0.1265 |
| +24 dB | 100 | 0.2242 |
| +9 dB | 93 | 0.0890 |

To repeat the three isolated tests, run these commands from `engine/` in a fresh Windows PowerShell session with the build toolchain available. The third uses a new temporary directory for the F1 settings file.

```powershell
cargo test --locked -p larp-hle --lib speaker_lifecycle_without_device -- --ignored --test-threads=1
cargo test --locked -p larp-hle --lib bluetooth_live_gain_during_continuous_title_audio -- --ignored --nocapture --test-threads=1
$testDir = Join-Path $env:TEMP ('VI-speaker-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testDir | Out-Null
$env:VI_LIVE_FILE = Join-Path $testDir 'vi-live-settings.txt'
cargo test --locked -p larp-hle --lib speaker_menu_changes_apply_before_confirm_and_save_to_launcher -- --ignored --test-threads=1
Remove-Item Env:VI_LIVE_FILE
```

The optional hardware check **plays two short tones**. Close VI and pair a Bluetooth DualSense before running it.

```powershell
cargo test --locked -p larp-hle --lib bluetooth_speaker_hardware_check -- --ignored --nocapture --test-threads=1
```

## Implementation references

VI adapts the Series mixer routing from [LarpCity pull request 3116](https://github.com/larpcity/larp/pull/3116) at [8e3c7ba](https://github.com/a-elkaim/larp/commit/8e3c7bac825559b7e24d18b5edcfd5cb52d112ae). The Rust transport follows the packet layout and timing used by [shadPS4](https://github.com/vsajjadx/shadPS4/blob/64178007ca8e8f8f9ecad0780a7d229cc5ffaf4e/src/core/libraries/audio/dualsense_speaker.cpp), [KytyPS5](https://github.com/vsajjadx/KytyPS5/blob/ca5727929e2c2649fb2e2f850fc1d9f0c3f9ce5c/src/libs/dualSenseBluetooth.cpp) and [DS5Dongle](https://github.com/awalol/DS5Dongle). The Bluetooth speaker selection follows the firmware behavior described in [DS5Dongle #263](https://github.com/awalol/DS5Dongle/pull/263). The engine uses its bundled libopus.
