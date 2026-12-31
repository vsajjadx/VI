# VI 1.2.7.22 for Windows x64

## Launcher and new optional mod routes

- Seven Mods pages covering **84 independently selectable options**, with per-mod controller chord configuration and incompatible session/shortcut protection. New routes remain off until enabled.
- 61 Tennis Anyone, 62 Better Shopping, 63 Pool Plus, 64 Street Names, 65 Skip Drive, 66 TrueFastTravel, 67 Immersive Shop Hours, 68 Animal Rescue VI, 69 More Saved Outfits, 70 Immersive Hair Growth, 71 Fish Basket, 72 Serpent.
- 73 Disc Golf, 74 Surfnida, 75 Living Leonida, 76 Storm Chaser, 77 Flight Controls, 78 Plate Changer, 79 Persistent Cars, 80 CarSleep, 81 Sprint Indoors, 82 Wallpapers Expanded, 83 Maze Speedworks, 84 Meritline.
- Tested separate compatible groups in actual gameplay, including tennis, phone Snake, cooler, street names, Crew companion, disc golf purchase and round, storm creation/cancellation, wallpaper, native achievements, and surfboard paddling. Native plugins initialized with no plugin failures in those groups. All 317 input tests and launcher regression suites passed. Full flight, vehicle persistence/reload, sleep, hotel travel, plate and tuning purchases, standing wave rides, and other full activities were not exhaustively tested. Storm Chaser requires Frame Generation Off; do not pair with Surfnida.
- Existing rendering, F1 live settings, compact FPS monitor, controller bindings, and frame generation options remain.

## Public package contents and installation

Download **VI-1.2.7.22-Windows-x64.zip**. Back up and extract VI to a writable folder, point VI-Settings at your own compatible 1.0.2.1 game folder, and run VI-First-Run.cmd once if using a fresh cache. Use GTA-VI.exe to play.

The runtime ZIP contains the tested VI executable set and previously included vendor runtime libraries, with notices. Distribution version 1.2.7.22; engine component 1.2.7.19. No proprietary game files, third-party mod binaries, song/audio recordings, saves, personal settings, or machine-specific caches are included.

Install optional mods only if desired: Python 3.11+, **py -3 VI-Install-Mods.py --ids 61-84** or **py -3 VI-Install-Mods.py --ids all**. The author-source installer reproduces 71 routes, plus the two VISE framework variants. Selective ZIP members from audio-containing packages are fetched by verified byte ranges, not full archives. Manual/local-preparation routes (04, 12, 13, 20, 21, 22, 55, 58, 65, 73, 74, 78, 81) are not automatically reproduced; consult MODS.md and don't enable unprepared options. Exact checksums for those routes require the tested source/local preparation; not every upstream binary matches. The mod library/catalog are verified independently of the public runtime ZIP. No game-derived content is redistributed.

[Source and build instructions](https://github.com/vsajjadx/VI/tree/v1.2.7.22/sources/1.2.7.19) | [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.22/SOURCE-IDENTITY.json)
