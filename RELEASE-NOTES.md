# VI 1.2.7.21 for Windows x64

## Launcher and optional mods

- Five Mods pages covering **60 independently selectable options**, with per-mod controller chord configuration and incompatible session/shortcut protection. Newly added routes remain off until selected.
- 24 additional routes since 1.2.7.20: x3GPS, VI Interiors, HelpMe, Vehicle Missions, Immersive Camping, Honest Races, Smart Trunk, Clear Water, Better ATMs, SafeExit, x3Console, ImpulseTriggersVI, Ober Eats, Physique Levels, Show Me The Logos, Better Preview, KeepMyHUD, Retrace, Gallery Exporter, Time Control, No Man's Sea, Native Settings, Fluid Smoke Dynamics and Better Exhaust Flames.
- The new VISE 1.2.2 session is isolated from the previous 0.7.1 session. Legacy VISE, F1, compact FPS monitoring, frame generation and renderer enhancements remain.
- The Ctrl+F7 HUD/camera conflict and duplicate controller edge issue were fixed. Controller input tests: **317 passed, 2 ignored**; all three launcher suites passed. All 12 newest mods loaded together without initialization failures. Actual gameplay testing included tire smoke (123 frames), exhaust (15 bursts), phone order purchase/acceptance/pickup, HUD on/off, time stop/restore, and route history. Full final delivery, offshore travel, wardrobe preview use and physical trigger motors were not exhaustively checked.
- Fluid Smoke needs DLSS Ray Reconstruction to render its 3D effect; stock smoke is retained in its low-cost default configuration. The graphical mods remain optional.

## Public package contents and installation

Download **VI-1.2.7.21-Windows-x64.zip**. Back up and extract VI to a writable folder, point VI-Settings at your compatible 1.0.2.1 game folder, and run VI-First-Run.cmd once if using a fresh cache. Use GTA-VI.exe to play.

The runtime ZIP contains the tested VI executable set and previously included vendor runtime libraries, with notices. Distribution version 1.2.7.21; engine component 1.2.7.19. It contains **no game files, mod binaries, song/audio recordings, saves, custom settings, or machine-specific caches**.

Install optional mods only if desired: Python 3.11+, **py -3 VI-Install-Mods.py --ids 37-60** or **py -3 VI-Install-Mods.py --ids all**. The author-source installer verifies 52 automatically reproducible options, plus the two VISE framework variants. Selective ZIP members from audio-containing packages are fetched by verified byte ranges, not full archives. Six manual-only options (04, 12, 13, 20, 21, 22) require author/local installation steps. Two locally adapted builds (55 Gallery Exporter and 58 Native Settings) are selectable routes but not reproduced in this public package. No local game-derived content is redistributed. Do not select unprepared options. See MODS.md.

[Source & build instructions](https://github.com/vsajjadx/VI/tree/v1.2.7.21/sources/1.2.7.19) | [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.21/SOURCE-IDENTITY.json)
