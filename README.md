# VI 1.2.7.16-rc.5 · VODKA and Tequila

[Release notes](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.16-rc.5) · [Windows x64 NVIDIA offline ZIP](https://github.com/vsajjadx/VI/releases/download/v1.2.7.16-rc.5/VI-1.2.7.16-rc.5-Windows-NVIDIA-OFFLINE.zip) · [SHA-256](https://github.com/vsajjadx/VI/releases/download/v1.2.7.16-rc.5/VI-1.2.7.16-rc.5-Windows-NVIDIA-OFFLINE.zip.sha256) · [راهنمای فارسی](RELEASE-NOTES.md)

This release candidate includes the launcher and both engines. Supply your own game files. Saves and caches are excluded.

## Install

1. Verify the ZIP with `Get-FileHash .\VI-1.2.7.16-rc.5-Windows-NVIDIA-OFFLINE.zip` and compare the result with the linked SHA-256 file.
2. Extract into a fresh directory. Back up your previous installation before copying over `data`, `vi-launcher.json` and `game-dir.txt` if present.
3. Open `VI-Settings.exe`, choose the game directory and engine, then start `GTA-VI.exe`.

## Source and build

The directory name reflects the original 1.2.7.15 snapshot. The [launcher](sources/1.2.7.15/launcher/launcher), [VODKA](sources/1.2.7.15/vodka) and [Tequila](sources/1.2.7.15/tequila) include subsequent changes through [rc.5](https://github.com/vsajjadx/VI/commit/3ea237b0134d5908b0afe0df4bccde7ef655199b). See [package identity](SOURCE-IDENTITY.json) for the published executable hashes.

The [Full package workflow](.github/workflows/full-package.yml) builds both engines and the launcher on Windows. Run it manually on main to assemble a test artifact using the verified rc.5 ZIP for unchanged runtime dependencies. It leaves the published release intact.

## Credits and history

Preserve upstream credits, license files and third-party notices when redistributing VI. Earlier [Native metadata](docs/native-1.2.7.10.json), [release notes](docs/history-1.2.7.9.md) and [overlay instructions](docs/overlay-1.2.7.14.md) are historical records. Their download links are retired.
