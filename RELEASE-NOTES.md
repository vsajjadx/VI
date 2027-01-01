# VI 1.2.7.29 for Windows x64

## What's new since 1.2.7.27

- New privately licensed PersianLingo v1.6 integration, route **#211**, available from **VI Settings > Mods > Import licensed Persian**. Import the original fa_persian.asi after official activation. VI verifies and retains its user-local file then automatically stages it when selected; disabling removes only its staged copy. No duplicate DLL or repeated vendor installation is needed for ordinary runs.
- The former free Persian Localization #210 is retired and hidden; stale selections are ignored, previous download is removed, and reserved catalog rows clean up old staged files. The new route conflicts with Subtitles Plus #87. The visible catalog has 210 options, including 209 runnable candidates (186 author downloads, 21 private offline routes, one native equivalent, one licensed-local route). QuicksilverVI #208 remains blocked.
- Verified three isolated real gameplay runs on copied saves: vendor license recognized, 575,031 dictionary entries and embedded font loaded, right-aligned Persian interface and gameplay hints displayed, FSR 2x and Menyoo 4.3.2 active; normal title exits. Also tested removal and re-staging with exactly matching local plugin bytes, all launcher controls, conflict prevention, retired entry hiding, F1 browsing and the next-launch queue. Complete story dialogue/cutscene coverage was not exhaustively tested.
- Bounded runner output drain corrects hanging on title exit when a helper retains inherited redirected pipes. Existing scoped cleanup preserved. Existing engine 1.2.7.19 remains unchanged.

## Installation

Download **VI-1.2.7.29-Windows-x64.zip**, verify its SHA-256, extract into a writable folder, and point VI-Settings at your compatible game (tested locally with Xbox data version 1.0.2.1). Back up your previous installation, saves and settings. Run VI-First-Run.cmd once if your cache is new. For Persian localization, obtain an authorized, activated copy from PersianLingo, choose **Import licensed Persian** in VI Settings > Mods, select its original fa_persian.asi, then enable #211 and launch. For existing imported routes, simply select #211 before playing. No separate vendor installer is needed for ordinary runs after import while the license remains valid.

The public ZIP contains only VI executables, pinned catalog and source manifests, documentation, existing runtime libraries and notices. **The paid/activated translation payload and personal activation data are not distributed.** No proprietary game archives, audio/music, optional third-party mod binaries, saved games, private user settings or machine-specific caches are included.

Other optional author assets are managed from VI Settings > Mods > Download / Offline Mods. Existing dependencies and conflict checks apply. All external routes are optional, and not all can be combined.

[Mod list and compatibility](https://github.com/vsajjadx/VI/blob/v1.2.7.29/sources/1.2.7.19/MODS.md) | [Source](https://github.com/vsajjadx/VI/tree/v1.2.7.29/sources/1.2.7.19) | [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.29/SOURCE-IDENTITY.json)
