# Vi 1.2.6.3

Vi is a modified build of the [Larp-derived engine](https://github.com/gamingwithhomie/larp), with subsequent contributors and source provenance credited in [engine/COPYING-NOTICES.txt](https://github.com/vsajjadx/VI/blob/v1.2.6.3/engine/COPYING-NOTICES.txt) and [launcher/COPYING-NOTICES.txt](https://github.com/vsajjadx/VI/blob/v1.2.6.3/launcher/COPYING-NOTICES.txt). Original copyright and license notices are preserved unchanged.

This release restores the scroll-controlled weapon wheel and fixes the launcher's wheel binding support. The distribution version is **1.2.6.3**, the native component version remains **0.1.0**, and all three launcher components identify themselves as **1.2.6.3**.

## Mouse-wheel controls

Select **Vi weapon wheel** in Settings to use the restored gesture:

| Input | Action while using the scroll-controlled wheel |
| --- | --- |
| Scroll up or down | Open the wheel and move between its eight sectors |
| Left click | Confirm the selected sector after the opening and selection steps complete |
| Right click | Cycle items within the selected sector |
| Middle click | Send the wheel's RB action |
| A normal LB binding, such as Tab or C | End the scroll-controlled gesture and return to the manual binding |
| Escape or a pause binding | End the scroll-controlled gesture and perform the normal pause action |

**Idle time does not close or confirm the wheel.** It remains open until confirmation or cancellation.

The gesture also ends when the game loses focus, F1 opens, a title menu or map takes input, the cursor is released, or a physical controller becomes active. Held selection clicks remain consumed until released, so confirming a weapon does not immediately fire or aim.

**Native bindings** uses the configured WheelUp and WheelDown actions as short button pulses. The resulting action depends on the saved bindings. The mode value remains `native`, preserving existing saved choices.

## Launcher changes

- New profiles and **Restore defaults** retain Tab and C on LB and add both wheel directions.
- Settings now displays four binding slots per action. The panel decoder uses the same limit, so editing an LB slot no longer drops the fourth binding.
- Binding capture accepts wheel rotation. Full labels identify **Wheel up** and **Wheel down**, with compact **MW up/down arrows** in the controller mapping.
- Existing custom mappings are preserved. The release does not automatically reset them.
- The selected `VI_WHEEL_MODE` reaches the native engine. The mode label and help now describe **Native bindings** accurately.

The wheel gesture routes scroll directly in weapon mode. Native mode uses the saved wheel-key assignments.

## Source provenance and implementation handoff

The gesture was restored from [commit 0265eb3f898d8deb3b54ead63f62995a9f7bd8f9](https://github.com/vsajjadx/VI/commit/0265eb3f898d8deb3b54ead63f62995a9f7bd8f9), specifically the historical [weapon_wheel.rs](https://github.com/vsajjadx/VI/blob/0265eb3f898d8deb3b54ead63f62995a9f7bd8f9/engine/crates/larp-hle/src/modules/gameinput/weapon_wheel.rs) and [mouse.rs](https://github.com/vsajjadx/VI/blob/0265eb3f898d8deb3b54ead63f62995a9f7bd8f9/engine/crates/larp-hle/src/modules/gameinput/mouse.rs) integration. It is adapted to the current native input path based on release commit `27576fe80a4ffc48ffa1b7bdf6f95902a8345504`.

Future changes should preserve these relationships:

- `engine/crates/vi-hle/src/modules/gameinput/weapon_wheel.rs` owns the gesture. Its opening delay is 220 ms, the selection settling interval is 100 ms, and cycle/RB pulses last 80 ms. There is no idle-confirm timer.
- `mnk.rs` feeds WM_MOUSEWHEEL once, adapts the physical and latched mouse-button masks, and applies focus, menu, capture, manual-binding, and current-controller cancellation. Wheel pseudo keys must not cancel the gesture they opened.
- Current controller activity uses the existing `PadState::pressed()` predicate. The integration does not add a timed or sticky input-ownership system.
- `gameinput.rs` reapplies exact wheel right-stick axes, including zero components, and zero triggers after ordinary input merging while the gesture is open. This prevents a resting controller's small drift from changing the selection or leaking a trigger.
- `mouselook.rs` uses the atomic wheel-open flag and clears pending raw/blended motion on transitions. The camera must not acquire the gesture mutex while holding its camera latch.
- `ViRuntime.MouseBindingSlots` is shared with the launcher UI and serialized panel decoder. WheelUp and WheelDown remain pseudo virtual keys `0x0E` and `0x0F`; middle click remains `0x04`.

The existing rendering, shader-translation, cache-compatibility, exposure, and startup-preparation code paths are retained. The approved runtime replacement assets and source line endings must remain intact when packaging.

## Verification status

Focused checks have passed:

- **15 launcher checks**, covering four-binding defaults and round trips, native import, custom-map preservation, labels, real capture-control wheel events, middle click, and mode environment propagation.
- **18 native-input checks**, covering the restored state machine and integration helpers, held-click consumption, cancellation, controller takeover, and exact final wheel axes/triggers.

The full Windows native-engine build completed successfully, and **37 native tests passed**. The 37 native tests, 18 focused input checks, and 15 launcher checks have overlapping coverage and must not be added together as a count of unique tests.

The installed candidate was checked in gameplay, and the user confirmed that it fixed the issue. `vi-play-20261209-153455658.log` records **107596 of 107596 pipelines ready, zero failures, and zero pending**, followed by two wheel openings. The first selection sequence was **6 → 7 → 0 → 1 → 0**, confirmed at sector **0** and closed. The next was **1 → 2 → 3 → 2**, confirmed at sector **2** and closed. This demonstrates scrolling in both directions, confirmation, closing, and reopening on the running candidate.

The verified build snapshot is `9438cc8ff59656c965b1d63543b500b54883eb8e`; exact build-tree and engine identities are recorded in SOURCE-IDENTITY.json. The installed engine and all three launcher binaries matched their build receipts.

This live session did not separately verify absence of unintended firing/aiming, HDR behavior, controller takeover, idle hold, right/middle-click actions, focus/menu/cursor cancellation, native-binding mode, or launcher layout. The corresponding input behavior has focused automated coverage where described above; the gameplay observations do not establish those additional live results or validation on every GPU.

Earlier image, frame-generation, icon, and title observations belong to the previous verified build. Carry their source protections forward and record observations of this release's binary separately.

## Updating

Close the game and launcher before replacing runtime files. Keep the existing game content, data directory, launcher preferences, and compatible cache. Package installation must preserve personal saves and settings.

The runtime package includes application binaries, required offline libraries, and the approved 156 replacement assets. Game content, personal saves, personal configuration, and personal compiled caches remain outside the distributable package. Final release checksums and runtime evidence must identify the files actually shipped.
