# VI · Tequila preview

This Windows x64 preview uses Tequila with the Series X preparation profile. The [published rc.5 build](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.16-rc.5) is the original two-engine baseline.

## Run

Extract the entire preview into a fresh folder. Keep your own game files separate. Back up existing saves and settings before copying over `data`, `vi-launcher.json` and `game-dir.txt`. Open `VI-Settings.exe`, choose the game directory and check Tequila Settings. Launch with `GTA-VI.exe`. The first run may take several minutes to prepare pipelines.

## Build

[Launcher](sources/1.2.7.15/launcher/launcher) · [Engine](sources/1.2.7.15/tequila) · [Changes and credits](RELEASE-NOTES.md)

Run the [Full package workflow](.github/workflows/full-package.yml) manually. It builds the launcher and engine, verifies the rc.5 ZIP, retains its tested Tequila executable, unchanged shader binaries and runtime dependencies, then assembles the single-engine artifact. Keep all upstream licenses and notices. No game files, personal data or warm caches are included.
