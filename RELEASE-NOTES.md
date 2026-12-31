# VI 1.2.7.26 for Windows x64

## What's new since 1.2.7.25

- **120 independently selectable optional mods** across ten pages, configurable controller shortcuts, incompatible-session guards and VISE 0.7.1 / 1.2.2 runtime isolation. New options default to Off.
- New Mod Manager: author-source downloads, verified private offline pack imports/exports, Trainer 4.3.2 verification and compatible catalog upgrades. 105 direct routes and 15 private offline routes (13, 21, 22, 55, 58, 65, 73, 74, 78, 81, 91, 92, 101, 102, 106).
- **109-120:** Brian's Boatworks, Lively NPCs, Nearby Secrets, Side Mission Markers, Glass Car Screen, DriveView, Persistent Makeup, Wearable Gloves, Mirror Styles, Hair Control, AFK Screen, No Star Glare.
- Two final actual gameplay sessions on copied saves reached the world and exited normally without failed plugin initialization. Verified selected features: My Boats, live NPC statistics, two Lookout messages, applicable side markers, a DriveView preset change, disabled star glare, AFK overlay and dismissal, makeup hook, glove/store registration, mirror styles and the unsupported hairstyle response. Glass Car Screen displayed its local dashboard in a Dubsta and handled input; online playback, sign-in and external media were not tested.
- Fixed runner shutdown when Glass Car Screen's helper keeps pipes open: only the exact game-owned helper and its descendants are closed, with bounded log draining. The regression verified an unrelated helper remains untouched; actual gameplay exited normally.
- 317 engine input tests passed (2 ignored), three launcher regression suites, all 120 options and bindings, all 12 newest download routes and compatibility checks for three earlier offline pack manifests. Full activity-specific behavior and universal simultaneous compatibility were not exhaustively tested. See MODS.md.
- Vehicle body shadow flicker investigation was deferred: two no-mod sessions captured 957 frames, but the reported severe flicker was not reproduced in the tested views. No speculative rendering changes are included.
- Existing DX12 rendering, F1 live settings, FPS monitor, controller bindings and frame generation remain.

## Install and optional mods

Download **VI-1.2.7.26-Windows-x64.zip**. Extract to a writable folder after backing up the old VI installation and saves; point VI-Settings at your own compatible 1.0.2.1 game folder. Run VI-First-Run.cmd once if using a fresh cache, then GTA-VI.exe to play.

Open **VI Settings > Mods > Download / Offline Mods...** (Python 3.11+ with Tkinter) to download supported author-source mods or import/export a verified private local pack. Only enable prepared options. The installer selects pinned author archives or verified members; optional audio is omitted. For specific options use `py -3 VI-Install-Mods.py --ids 109-120`, adding `--from-pack` for the private offline routes. The 15 offline-only routes require exact matching local preparation. Earlier .23, .24 and .25 packs are compatible with the current catalog prefix. No private pack is included in the public release.

Runtime distribution 1.2.7.26; engine component 1.2.7.19. The ZIP contains VI executables and the existing vendor runtime libraries/notices. No proprietary game files, third-party mod binaries, copyrighted music or audio recordings, saves, personal settings, generated studio assets or machine-specific caches are included.

[Mod list, sources and compatibility limits](https://github.com/vsajjadx/VI/blob/v1.2.7.26/sources/1.2.7.19/MODS.md) | [Source and build instructions](https://github.com/vsajjadx/VI/tree/v1.2.7.26/sources/1.2.7.19) | [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.26/SOURCE-IDENTITY.json)
