# VI 1.2.7.25 for Windows x64

## What's new since 1.2.7.22

- **108 independently selectable optional mods** across nine pages, configurable controller shortcuts, incompatible-session guards and VISE 0.7.1 / 1.2.2 runtime isolation. New options default to Off.
- New Mod Manager: author-source downloads, verified private offline pack imports/exports, Trainer 4.3.2 verification and compatible catalog upgrades. 93 direct routes and 15 private offline routes (13, 21, 22, 55, 58, 65, 73, 74, 78, 81, 91, 92, 101, 102, 106).
- **85–96:** True Hulls, Scooter Fam, Subtitles Plus, Longer Burnout Smoke, Jacket Over Armor, Unrestricted Camera, Tee Time Golf, Yacht Life, Immersive Waiting, Nosee Ink, Running on Fumes, Pop The Trunk.
- **97–108:** Wait Your Turn, Hitch Your Stash, Merge Da Bags, EatMe, Mobile Mechanic, Better Car Selling, Unlock Doors, Clerk Shop, Rydeme DRIVER, Photo Studio Plus, Hat Mask & Glasses, SKYPORT.
- Both sets were tested in separate actual game groups on copied saves. Verified selected features include boat handling sliders, scooter shift, golf booking, yacht browsing, six-hour waiting, tattoo studio generation and disable/re-enable, fuel waypoints, SKYPORT hangar purchase, Rydeme vehicle requirement, mechanic contact/call handling, EatMe basket/order/courier spawn, Clerk Shop response and Photo Studio native overlay/studio camera. All four runs exited normally; no failed plugin initialization. Full activities, some location-dependent interactions and universal simultaneous compatibility were not exhaustively tested. See MODS.md.
- 317 engine input tests passed (2 ignored), three launcher regression suites, all 108 options and bindings, all 12 newest install routes, 14 Photo Studio offline source tests and Better Car Selling offline lifecycle tests passed.
- Existing DX12 rendering, F1 live settings, FPS monitor, controller bindings and frame generation remain.

## Install and optional mods

Download **VI-1.2.7.25-Windows-x64.zip**. Extract to a writable folder after backing up the old VI installation and saves; point VI-Settings at your own compatible 1.0.2.1 game folder. Run VI-First-Run.cmd once if using a fresh cache, then GTA-VI.exe to play.

Open **VI Settings > Mods > Download / Offline Mods...** (Python 3.11+ with Tkinter) to download supported author-source mods or import/export a verified private local pack. Only enable prepared options. The installer selects pinned author archives or verified members; optional audio is omitted. For specific options use `py -3 VI-Install-Mods.py --ids 97-108`, adding `--from-pack` for the private offline routes. The 15 offline-only routes require exact matching local preparation. Earlier .23 and .24 packs are compatible with the current catalog prefix. No private pack is included in the public release.

Runtime distribution 1.2.7.25; engine component 1.2.7.19. The ZIP contains VI executables and the existing vendor runtime libraries/notices. No proprietary game files, third-party mod binaries, copyrighted music or audio recordings, saves, personal settings, generated studio assets or machine-specific caches are included.

[Mod list, sources and compatibility limits](https://github.com/vsajjadx/VI/blob/v1.2.7.25/sources/1.2.7.19/MODS.md) | [Source and build instructions](https://github.com/vsajjadx/VI/tree/v1.2.7.25/sources/1.2.7.19) | [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.25/SOURCE-IDENTITY.json)
