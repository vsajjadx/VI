# DualSense speaker on Windows

In Current VI, open **Graphics → Frame generation → DualSense speaker**. During gameplay open **F1** or press **L2 + Share**. The three speaker rows follow Frame generation method and multiplier. Select a row with Enter or Cross, then press Left or Right to apply changes immediately. VI saves the same values for the next launch. Keep your normal audio output selected in Windows.

| Control | Launcher variable | Default |
| --- | --- | --- |
| DualSense speaker | `VI_DS_SPEAKER` | On (1) |
| Speaker volume | `VI_DS_SPEAKER_GAIN_DB` | 0 dB, adjustable from −30 to +24 dB |
| Police scanner on speaker | `VI_DS_SPEAKER_RADIO` | On (1) |

0 dB gives about twice the signal amplitude of the original −6 dB setting. For quiet effects, try +16 dB. The USB and Bluetooth workers fold both Pad channels into the built-in mono speaker, apply gain once and limit loud peaks to 0.84 before playback or encoding. Gain recovers gradually after loud sounds. The vibration channels and Windows audio mix keep their own levels.

The engine checks the Series 1.0.2.1 mixer at runtime. It redirects sounds assigned to the controller, such as phone effects, as soon as the game detects a connected DualSense. Turning off police scanner routing keeps the scanner in the normal mix. The title files on disk stay unchanged.

- Pair the controller in Windows for Bluetooth. VI uses the controller's HID connection and encodes its audio on a separate thread. No Bluetooth playback device in Windows is required.
- With USB, use a data cable and enable the controller's four-channel playback endpoint. The speaker and haptic actuators use separate channel pairs. Their volume controls are independent.
- While a DualSense is connected, controller effects stay out of Windows playback. Muting the pad speaker, inserting a headset or losing the audio link silences those effects until the speaker becomes available. Disconnecting the last DualSense restores them to the normal mix. The frontend police scanner follows this rule when selected. Environmental sounds remain on the main output.

When F1 volume changes settle, VI reselects the Bluetooth speaker without closing the audio stream. A transient failure with no bytes sent can retry once on the next input poll. A late successful completion counts as delivered. Mute, loss of a connection and headset insertion cancel queued audio.

## VI Trainer

Use **R1 + D-pad Down** or **F7**. The launcher checks the installed trainer and its default binding. VI then handles the chord on each pad and sends the menu toggle to its own foreground window. To prevent a second toggle, the launcher turns off the trainer's duplicate shortcut and saves its earlier settings in `vi-trainer-toggle-v1.ini.bak`. Custom bindings and the trainer's menu navigation remain with the trainer. The F1 menu retains its own controls.

## Verification

Run the following separately from the engine directory on Windows. The first test simulates connection changes and failed writes. The second requires a paired Bluetooth DualSense and **plays two short tones**. Close the game before running it.

~~~text
cargo test --locked -p larp-hle --lib speaker_lifecycle_without_device -- --ignored --test-threads=1
cargo test --locked -p larp-hle --lib bluetooth_speaker_hardware_check -- --ignored --nocapture --test-threads=1
~~~

In game, open the phone and move between icons. The log shows `controller mix destination changed` when the route changes. A `DualSense Bluetooth game audio sent` record indicates a successful write with a nonzero source signal. Compare the input peak (peak) with the limited output (output_peak) and requested level (gain_db). Its packet counter includes the initial probe and trailing silence. Confirm audible output separately.

## Implementation references

VI adapts the Series mixer routing from [LarpCity pull request 3116](https://github.com/larpcity/larp/pull/3116) at [8e3c7ba](https://github.com/a-elkaim/larp/commit/8e3c7bac825559b7e24d18b5edcfd5cb52d112ae). The Rust transport follows the packet layout and timing used by [shadPS4](https://github.com/vsajjadx/shadPS4/blob/64178007ca8e8f8f9ecad0780a7d229cc5ffaf4e/src/core/libraries/audio/dualsense_speaker.cpp), [KytyPS5](https://github.com/vsajjadx/KytyPS5/blob/ca5727929e2c2649fb2e2f850fc1d9f0c3f9ce5c/src/libs/dualSenseBluetooth.cpp) and [DS5Dongle](https://github.com/awalol/DS5Dongle). The engine uses its bundled libopus.
