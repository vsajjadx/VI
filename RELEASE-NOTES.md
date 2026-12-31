# VI 1.2.7.20 for Windows x64

## Launcher and optional mods

- Three Mods pages covering 36 independent selections, with per-mod controller chord configuration and incompatible session/shortcut protection.
- 12 new add-ons: Immersive Mod Wheel, VISE Apps Folder, CanvasAPI, ViceCrash, Enhanced Save Manager, gVIro Aim, ViceFixes, Agii Euphoria, Variable Weather, Real Garages VI, TAMED and ExtendedShops.
- The MODS/PETS tabs and CanvasAPI shortcut were exercised with a virtual controller; HUD/menu and gameplay startup were checked separately. The whole 12-mod group reached gameplay with FSR 2x and exited normally using a copy of the user's save. Physical motion sensors, deliberate crashes, every quest/activity and long-duration stability were not verified.
- 315 controller/input engine tests passed (2 ignored); launcher native, scheduler and parity tests passed, including 36 toggles and bindings. Disabling the Save Manager removes the generated autosave companion from the active script folder.
- Existing F1, output FPS monitor, frame generation and rendering fixes are retained.

## Public package contents

The runtime ZIP contains the tested VI executable set and previously included vendor runtime libraries, with notices. Distribution version 1.2.7.20; engine component 1.2.7.19. It contains no game files, proprietary game-derived assets, mod binaries, sound recordings, saves, custom settings, or machine-specific caches.

The optional installer downloads pinned original archives only when the player explicitly runs it, verifies their SHA-256 hashes and prepares the catalog locally. 30 options are automatically reproducible; six are manual-only (04, 12, 13, 20, 21, 22). In particular vehicle overlays, mission and collectibles data must be constructed from the player's own game. Optional assets with restrictive licenses stay in their original author distribution. The launcher can work with an existing complete local 36-mod library.

Download **VI-1.2.7.20-Windows-x64.zip**. Back up and extract VI to a writable folder, set your compatible 1.0.2.1 game folder in VI-Settings, and run VI-First-Run.cmd once if using a fresh cache. Use GTA-VI.exe to play. For optional mods, run `py -3 VI-Install-Mods.py --ids 25-36` after installing Python 3.11+, or `--ids all` for the automatic subset. Manual-only and hardware limits are detailed in MODS.md. Enable only the desired installed options.

[Source & build instructions](https://github.com/vsajjadx/VI/tree/v1.2.7.20/sources/1.2.7.19) | [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.20/SOURCE-IDENTITY.json)
