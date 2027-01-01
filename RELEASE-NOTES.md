# VI 1.2.7.27 for Windows x64

## What's new since 1.2.7.26

- **209 catalog options** (89 additions): 208 runnable routes, comprising 186 author downloads, 21 private offline routes and one native equivalent. QuicksilverVI #208 is an incompatible official-source reference only and cannot be activated.
- Redesigned launcher Mods browser: categories, search, installation and compatibility status, conflict/dependency safeguards and per-route shortcuts. In-game **F1 > Mods** provides filtering, search and safe next-launch change queues. All new mods default Off.
- Fixed a reproducible Glass Car Screen detached ADB process lock; cleanup is scoped to game-owned helpers, preserving unrelated ADB. Fixed Load Where Saved startup black screen using a guarded MIT source build; ordinary saves pass through with zero blocked spawn queries in actual retest. Replaced incompatible NoCompileBar ASI with VI's native hidden gameplay compilation banner.
- Ofhorse: local stock horse summons, saddle appears, controller Y mounts, short steering and dismount verified. Stock poses only; custom streams/reins are not included.
- VI Interiors 147 Homes and Shops: 216 locally generated packs, with 215 unique interiors registered on restart. These extend interiors, not geographic land. No compatible ready-to-play geographic expansion was verified.
- PhoneKit/GRUDGE phone tile and host initialization verified, with scoped exit cleanup. Vice Rewind loaded but player-copy/effect functionality remains partial; QuicksilverVI author-confirmed unsupported. Full mission completion, location-specific activities and physical controller hardware features were not exhaustively verified.
- 24 actual isolated test runs (including failures investigated and corrected); 88 newly runnable routes passed world startup, plugin initialization and normal exit. 473 engine tests passed, plus launcher tests across 209 routes, in-game selection queue, conflict checks and private pack import/export. All original 17 saves remained unchanged during local deployment.
- Vehicle shadow flicker: 2,196 frames reviewed without reproduction of the reported severe whole-body flicker. No unverified graphics change is included.

## Installation

Download **VI-1.2.7.27-Windows-x64.zip**, verify the supplied SHA-256, extract into a writable folder, and point VI-Settings at your own compatible game (tested with 1.0.2.1). Back up the previous installation, saves and settings. Run VI-First-Run.cmd once if your cache is new, then GTA-VI.exe.

Open **VI Settings > Mods > Download / Offline Mods** (Python 3.11+ with Tkinter). Download supported author assets or import verified compatible private packs. All options are independently selected subject to conflicts/dependencies; not all can run simultaneously. The 21 private offline IDs are 13, 21, 22, 55, 58, 65, 73, 74, 78, 81, 91, 92, 101, 102, 106, 127, 136, 137, 157, 186, 189. #172 is a native equivalent. #208 is blocked and excluded from pack exports. Earlier compatible packs can be imported; no private packs are distributed here.

Runtime distribution 1.2.7.27; engine component 1.2.7.19. The ZIP contains VI executables, pinned source manifests, documentation, and the existing vendor runtime libraries/notices. No proprietary game files, optional third-party mod binaries, copyrighted music or audio recordings, saves, personal settings, or machine-specific caches are included.

[Mod list and compatibility limits](https://github.com/vsajjadx/VI/blob/v1.2.7.27/sources/1.2.7.19/MODS.md) | [Source and build instructions](https://github.com/vsajjadx/VI/tree/v1.2.7.27/sources/1.2.7.19) | [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.27/SOURCE-IDENTITY.json)
