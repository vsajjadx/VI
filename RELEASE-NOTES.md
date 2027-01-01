# VI 1.2.7.32 for Windows x64

## Choose your download

- **Full PersianLingo bundle:** VI-1.2.7.32-Full-PersianLingo-Windows-x64.zip (179 files). Includes original PersianLingo v1.6, its integrity record, the pinned catalog and MIT-licensed VISE core2. Route #211 is automatically selected on a fresh or previously unselected profile. Existing explicit OFF choices and mod conflicts are respected. On a valid licensed computer ordinary launches require no separate installation. Vendor licensing remains intact.
- **Standard VI:** VI-1.2.7.32-Windows-x64.zip (97 files). Same tested core executables and optional licensed-local import support, without bundled PersianLingo or core2.

Verify each ZIP with its matching SHA-256 file.

## Launcher stability and crash prevention

- Fixed an observed crash when the settings window closed while a background library scan was active.
- Recover malformed launcher JSON and invalid types without discarding the exact original profile; use defaults and native preferences for recovery.
- Startup settings writes, preparation, play and trainer installation share the runtime launch mutex. All nine launcher pages are disabled during background preparation/import; active installer locks prevent a simultaneous game launch.
- Save export is atomic; incomplete ZIPs are never published as valid backups. If a restore rollback itself fails, both recovery folders are retained.
- Licensed local import uses the shared installation lock, atomic integrity records and exact-file recovery; the settings UI no longer blocks during import.

All ten launcher regression suites passed, including nine new stability checks, plus six licensed-import checks. VI Settings was actually opened three times, all nine tabs and Save were exercised, and all exits succeeded. In a copied-save run with every mod and Trainer OFF, the game reached the world, F1 and pause opened, FSR 2x worked and the game exited with code 0. A separate 1.2.7.31 copied-save run confirmed PersianLingo's 575,031-entry dictionary, Persian menus, Menyoo and selected mods with a normal exit. All 16 original save files and local settings were preserved. The engine remains 1.2.7.19; 1,649 engine tests passed during the preceding checkup. Not every mod interaction, graphics driver or story dialogue was exhaustively tested.

## Installation

Extract into a writable folder, back up saves/settings, and use VI Settings to select your compatible game (tested with Xbox data 1.0.2.1). Run VI-First-Run.cmd for a fresh cache. The full bundle retains the original verified PersianLingo file; the standard package can import an officially activated copy. Existing 210 visible mods and their optional download/offline workflows are unchanged; retired #210 stays hidden.

No game archives, private saves, configuration, logs, activation installers, raw activation codes or audio/music recordings are supplied. The unchanged optional bundle was authorized for distribution by the project owner. The previous [v1.2.7.30 release](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.30) remains available.

[Mod list](https://github.com/vsajjadx/VI/blob/v1.2.7.32/sources/1.2.7.19/MODS.md) | [Source](https://github.com/vsajjadx/VI/tree/v1.2.7.32/sources/1.2.7.19) | [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.32/SOURCE-IDENTITY.json)
