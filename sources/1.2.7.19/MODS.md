# VI optional single-player mods

Use Mods in VI Settings to switch each mod on or off, assign a chord or choose Off. Save applies changes on the next launch. Controls > Shortcuts includes the F1 menu, which defaults to L2 + Create. On Xbox, View and Menu correspond to Create and Options.

The next-launch shortcuts write a pending preference. Other actions require the mod to be enabled. All off includes the trainer. The trainer tab shares the same preference.

| ID | Source | Default | Action |
|---|---|---|---|
| 01 | [faster-startup v1.2.5](https://github.com/Zlizz3R/faster-startup/releases/tag/v1.2.5) | Create + Up | Toggle for next launch |
| 02 | [DynamicFPS-VI 4a73a2856](https://github.com/bnoeu/DynamicFPS-VI/tree/4a73a2856a52f0266ed9a2a3b6862c22fa1e9a2f) | Create + Triangle | FPS panel (Pause), settings on Z |
| 03 | [gta6-driving-overhaul v0.7.0](https://github.com/atef1995/gta6-driving-overhaul/releases/tag/v0.7.0) | Options + Square | Driving menu (F11) |
| 04 | [menyoo-dx12 v4.3.2](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.3.2) | Create + Circle | Trainer (F3) |
| 05 | [Real-Florida-Overhaul v3.2.4](https://github.com/ZBGC/Real-Florida-Overhaul/releases/tag/v3.2.4) | Create + Down | Toggle Lite textures for next launch |
| 06 | [Tenet-VI v0.8.7](https://github.com/Wilnox23/Tenet-VI/releases/tag/v0.8.7) | Create + Cross | Hold to rewind (Page Down) |
| 07 | [DeepPockets v1.7.1](https://github.com/tv7/DeepPockets/releases/tag/v1.7.1) | Options + Up | Inventory (N) |
| 08 | [GTA-VI-Better-Vitals v2.2.0](https://github.com/SalimLabz/GTA-VI-Better-Vitals/releases/tag/v2.2.0) | Create + L3 | Toggle HUD for next launch |
| 09 | [gta6-immersion-mods 221ddf523](https://github.com/zizizizizizizizizizi/gta6-immersion-mods/tree/221ddf5235aa0dc44b5dd2478be1792e2318cf57) | Create + R3 | Toggle immersion pack for next launch |
| 10 | [Friendzone v1.3.6](https://github.com/Galacticlink/Friendzone/releases/tag/v1.3.6) | Options + L3 | Local co-op menu (F7) |
| 11 | [VItals v0.3.4](https://github.com/MistaOmega/VItals/releases/tag/v0.3.4) | Options + Right | Check-up menu (F11) |
| 12 | [ViceUnleashed v1.6.0](https://github.com/Claus-GS/ViceUnleashed/releases/tag/v1.6.0) | Options + Left | Vehicle menu (F12) |
| 13 | [Real Vehicles Pack v1.0.0-wip](https://github.com/Politohh/gta6-real-vehicles-pack/releases/tag/v1.0.0-wip) | Create + Left | Next launch, separate OpenSix profile |
| 14 | [Vice Living v1.28](https://github.com/pictoe/vice-living/releases/tag/v1.28) | Create + Right | Next launch, phone apps |
| 15 | [Coil FSD v2.4.0](https://github.com/sephirods/coil-fsd/releases/tag/v2.4.0) | Options + Down | Settings (Home) |
| 16 | [Fight Club VI 0.6.0-beta](https://github.com/eyedeuh/Fight-Club-VI/releases/tag/0.6.0-beta) | Create + Square | Next launch, map markers |
| 17 | [LPDFR v0.9.13](https://github.com/LPDFRMOD/LPDFR/releases/tag/v0.9.13) | Options + Circle | Police menu (M) |
| 18 | [Speedometer v0.6.0](https://github.com/UriFuentes/gta6-speedometer/releases/tag/v0.6.0) | Options + Cross | Next launch, km/h and limit |
| 19 | [GTA6 Director v0.3.0](https://github.com/Marayco/GTA6-Director/releases/tag/v0.3.0) | Options + Triangle | Editor (F2) |
| 20 | [VI Emotes v2.0.1](https://github.com/skicarver522/VI-Emotes/releases/tag/v2.0.1) | Options + L1 | Hold for wheel (B), no songs |
| 21 | [Mission Replay v1.8.1](https://github.com/bwcon/vice-mission-replay/releases/tag/v1.8.1) | Options + R1 | Replay menu (F5) |
| 22 | [Leonida Collectibles v1.4.0](https://github.com/GiggleX/LeonidaCollectibles/releases/tag/v1.4.0) | Options + R3 | Lists and map markers (End) |
| 23 | [Rent Mod v1.0](https://github.com/extralifemike/gta6-rent-mod/releases/tag/v1.0) | Options + Create | Next launch, Properties app |
| 24 | [Local Radio v1.3.0](https://github.com/hech765/GTA6-Local-Radio-Mod/releases/tag/v1.3.0) | R1 + D-pad Down | Next launch, local files only |

Driving Overhaul, Friendzone and VItals share F11. Choose at most one. ViceUnleashed conflicts with both Driving Overhaul and Tenet. The launcher rejects conflicting combinations before starting.

The immersion selection includes Fair Cops, World Seating, Partner Hurry, Motel Sleep and Snappy Menus. Friendzone uses its local plug-in and requires a second controller for two players.

The local library is separate from the engine build. Keep bin/VI-Mods/catalog.txt and bin/VI-Mods/library together, including notices. The launcher checks the catalog SHA-256 and stages the selected files plus VISE 1.2.2 into bin/VI-Mods/play. Both preparation and play use that path. The trainer uses bin/mods and bin/menyooStuff. Keep the original game and save files outside the library.

## Second page

Use the 13 - 24 button on the Mods page. Copy local tracks into a separate subfolder per station under Radio folder before launch. No online radio downloader is installed.

Real Vehicles Pack uses a separate renderer path under bin/VI-Mods/vehicles. The OpenSix loader reads the local overlay under the game folder's mods directory. Keep the two original game archives unchanged. The trainer can run with this profile. Other entries use the VISE profile. The local Mission Replay and Collectibles datasets are generated from the installed game and are not release assets.

LPDFR uses a dedicated bin/VI-Mods/police session with ViceHook 0.38.1. Only VI Trainer can be selected alongside LPDFR. The default police configuration disables the player count, Discord presence and update checks. The Director takes over F2 from frame generation. Turn off the trainer when using F3 for playback. The launcher checks for conflicting shortcuts and combinations, including Friendzone with Mission Replay and Director with ViceUnleashed.

For the normal VISE session, the tested local mod library uses `frame_gen_compat=off` in `core/vise.ini` so the native DX12 overlay remains available with FSR 2x. This restores the Coil FSD, Mission Replay and Leonida Collectibles panels. Keep this configuration paired with the verified catalog; the isolated OpenSix and police sessions remain unchanged. Physical controller, long-duration gameplay and all individual mod actions still require separate validation.

## Third page

Use the 25 - 36 page in Mods. Every mod is independently enabled. Its default native action or configurable controller shortcut is shown. Next-launch-only mods have shortcut Off until explicitly assigned, avoiding interference with normal game controls. The native MODS/PETS wheel works with a controller; the MODS wheel shows the selected mod's supported actions and VI settings/FPS.

| ID | Source | Action |
|---|---|---|
| 25 | [Immersive Mod Wheel v0.3.0](https://github.com/MasterRoshiHehe/Immersive-Mod-Wheel/releases/tag/v0.3.0) | Next launch; native MODS wheel |
| 26 | [VISE Apps Folder v0.2.0](https://github.com/bagelshootingvertigo/vise-apps/releases/tag/v0.2.0) | Next launch; phone folder |
| 27 | [CanvasAPI v1.2.0](https://github.com/nfmous/CanvasAPI/releases/tag/v1.2.0) | L1 + D-pad right: F11 layout |
| 28 | [ViceCrash v1.2.1](https://github.com/PEVsufferer/ViceCrash/releases/tag/v1.2.1) | Next launch; local crash reports |
| 29 | [Enhanced Save Manager v4.3.0](https://github.com/Observe-1/gta6-auto-n-save-manager/releases/tag/v4.3.0) | L1 + D-pad down: Insert menu |
| 30 | [gVIro Aim v0.5.0](https://github.com/SixEyedVixen/gVIro-Aim/releases/tag/v0.5.0) | L1 + D-pad left: F4 settings |
| 31 | [ViceFixes v0.1.0](https://github.com/ttolerantss/ViceFixes/releases/tag/v0.1.0) | Next launch; native Settings |
| 32 | [Agii Euphoria v7.6.4](https://github.com/Agnaren/agiis-euphoria/releases/tag/v7.6.4) | R1 + D-pad up: F8 menu |
| 33 | [Variable Weather v0.2.4](https://github.com/Adstar123/VarIable-Weather-Everywhere/releases/tag/v0.2.4) | Next launch; dynamic weather |
| 34 | [Real Garages VI v0.34.0](https://github.com/korpsicle/real-garages-vi/releases/tag/v0.34.0) | Next launch; Sunshine phone app |
| 35 | [TAMED 0.7.54-beta](https://github.com/eyedeuh/TAMED/releases/tag/0.7.54-beta) | Next launch; native PETS wheel |
| 36 | [ExtendedShops v1.3.5](https://github.com/iMex6K/ExtendedShops/releases/tag/v1.3.5) | R1 + D-pad left: Ctrl+M style menu |

CanvasAPI shares F11 with Driving Overhaul, Friendzone and VItals. The launcher rejects those simultaneous selections. Enhanced Save Manager defaults to Insert and timed autosaving is off until explicitly enabled; disabling it removes its generated autosave companion script from the active folder while preserving a backup. Agii Euphoria defaults to F8 using the mod's own VISE preferences, preserving F1. ViceCrash's D3D debug capture is off. ExtendedShops opens its first-run style wizard and requires the user to choose a profile. Real Garages and existing phone apps are grouped through VISE Apps Folder. Local-only payloads remain separate; do not redistribute mods whose licenses prohibit redistribution.

The 36-mod engine and launcher test suites passed. All 12 new mods initialized together and reached gameplay with FSR 2x on a copy of the current save. CanvasAPI, Save Manager, Euphoria, GyroAim and ExtendedShops menus opened; the actual virtual controller displayed the MODS and PETS tabs. Physical gyro sensors, deliberate crashes and all long-duration gameplay actions were not tested.

## Fourth page — local 48-mod development

Use the 37–48 page for the next twelve optional mods. The 1.2.7.21 release includes routes 37-48.

| ID | Source | Action |
|---|---|---|
| 37 | [x3GPS v0.5.0](https://github.com/Alexr03/x3GPS/releases/tag/v0.5.0) | L1+D-pad Up: F9 GPS menu |
| 38 | [VI Interiors v0.7.1-win.18](https://github.com/CrumbleCode/vi-interiors-win/releases/tag/v0.7.1-win.18) | Next launch; local interior generation |
| 39 | [HelpMe v1.1.0](https://github.com/keiranross/HelpMe/releases/tag/v1.1.0) | Next launch; 911 and tow contact in phone |
| 40 | [Vehicle Missions v1.74-runner.1](https://github.com/KingofKFCJamal/Vehicle-Missions-GTA6/releases/tag/v1.74-runner.1) | M in a service vehicle; selectable controller chord |
| 41 | [Immersive Camping v1.1.0](https://github.com/Zlizz3R/Immersive-Camping/releases/tag/v1.1.0) | Next launch; native camper interaction |
| 42 | [Honest Races v1.0.0](https://github.com/utachiwana/gta6-honest-races/releases/tag/v1.0.0) | Next launch; fair races |
| 43 | [Smart Trunk v1.3.0](https://github.com/jnsdias/smart-trunk/releases/tag/v1.3.0) | Next launch; rear trunk interaction |
| 44 | [Clear Water v1.0](https://github.com/nilszh/clear-water/releases/tag/v1.0) | R1+D-pad Right: U toggle |
| 45 | [Better ATMs v1.2.3](https://github.com/clock-worked/better-atms/releases/tag/v1.2.3) | Next launch; native ATM, PgDn toggle |
| 46 | [SafeExit v1.0.1](https://github.com/hamzahadu/SafeExit/releases/tag/v1.0.1) | Next launch; intercept Alt+F4/close |
| 47 | [x3Console v0.1.1](https://github.com/Alexr03/x3Console/releases/tag/v0.1.1) | L1+Square: F12 console |
| 48 | [ImpulseTriggersVI v0.3.0](https://github.com/okone1995/ImpulseTriggersVI/releases/tag/v0.3.0) | Next launch; Xbox-compatible trigger hardware |

GPS and Console settings use the upstream INI sections so F9/F12 actually work. The launcher rejects x3Console with ViceUnleashed (shared F12) and Better ATMs with Tenet (shared Page Down). The VI Interiors pack loader generates user-local packs from the installed game, then requires a restart; those generated files must not be distributed. HelpMe and Immersive Camping were prepared without external audio/dialogue assets; Camping's optional updater is not included. Text and gameplay logic initialize without those recordings. ImpulseTriggersVI requires a compatible Xbox device; this machine's actual trigger hardware was not tested.

Testing: 315 engine input tests and three launcher suites passed. The 48 launcher toggles and 48 shortcut selectors were checked. The Clear Water settings cycled off/far/full/off; GPS and Console opened after remapping. HelpMe registered its phone app and tow contact; Camping registered its phone app; Smart Trunk and Vehicle Missions entered their script routines; Honest Races and ImpulseTriggersVI initialized. VI Interiors generated 37 packs and registered the interiors in the second instance on a copied save. All twelve new mods were loaded together with zero loader failures and reached gameplay with FSR 2x. SafeExit intercepted normal close and canceled correctly; Save & Exit was blocked by the game's own save lock during the selected scene. The isolated test process was stopped afterward. No assertion is made about every mission, race, purchase, physical trigger, or long-duration gameplay action.

## Fifth page - local 60-mod preview

The public 1.2.7.21 release adds IDs 49–60; all switches and controller bindings are independently configurable. Newly added entries are off by default.

| ID | Official upstream | Action |
|---|---|---|
| 49 | [Ober Eats 0.51.0-beta.2](https://github.com/BryanCisf30/OberEats/releases/tag/v0.51.0-beta.2) | Native phone app; delivery jobs |
| 50 | [Physique Levels 1.0.0](https://github.com/jnsdias/physique-levels/releases) | Visual strength/weight changes |
| 51 | [Show Me The Logos](https://github.com/rubidadium/show-me-the-logos/releases) | Repeat district logos |
| 52 | [Better Preview 1.1.2](https://github.com/clock-worked/better-preview/releases/tag/v1.1.2) | Trunk outfit preview |
| 53 | [KeepMyHUD 1.2.0](https://github.com/neocromicon/KeepMyHUD/releases/tag/v1.2.0) | Ctrl+F7 settings; Ctrl+F8 HUD |
| 54 | [Retrace 0.17.1](https://github.com/JGtm/Retrace/releases/tag/v0.17.1) | Hold T on in-game map |
| 55 | [Gallery Exporter v1](https://github.com/kzolka/GalleryExporter) | Local VI adapter exports JPEGs to data/Gallery Exporter |
| 56 | [Time Control 1.0.1](https://github.com/DaStoatMan/ViceTimeControl/releases/tag/1.0.1) | PgUp opens clock menu |
| 57 | [No Man's Sea 1.1.0](https://github.com/Victorcin/NoMansSea/releases/tag/v1.1.0) | Removes offshore boundary |
| 58 | [Native Settings 0.2.1](https://git.gtahub.st/rdtg/native-settings) | Native visual settings; local build with exact title validation |
| 59 | [Fluid Smoke Dynamics 4.1.15](https://github.com/itdoesntmatterwhoiam/fluid-smoke-dynamics/releases/tag/v4.1.15) | Optional smoke; required DLSS Ray Reconstruction camera |
| 60 | [Better Exhaust Flames 1.8.10](https://github.com/dtrack2/better-exhaust-flames/releases/tag/v1.8.10) | Shift+L menu; optional effects |

Sessions using 49–60 use a separate play122 renderer path and VISE 1.2.2, with the previous 0.7.1 profile retained for the earlier mods. The catalog verifies the selected variant's hash; the newer VFS/texture modules take priority over the old mod-05 versions when applicable. This avoids reusing generated files from earlier sessions. Ober Eats shares job/trunk interactions with Vehicle Missions and Smart Trunk, so these combinations are rejected. The VISE menu and gVIro settings can conflict; do not open multiple overlays together. Legacy ViceHook modules load through the existing VISE compatibility bridge. No secondary hook or optional KeepMyHUD Native Settings integration is included. Ober Eats includes its script and add-on assets but not external audio. Gallery Exporter is locally adapted to the VI data directory instead of scanning other launchers' AppData; no external delivery. Native Settings uses the locally verified original title SHA-256 plus existing mapped PE and hook-site preflight checks; LARP-only restart controls are not guaranteed to change VI's settings. Fluid Smoke Dynamics keeps stock smoke, defaults to Very Low and zero other smoking vehicles; when Ray Reconstruction is disabled, the plugin reports no camera and cannot render its effect. Ray Reconstruction and the two graphic mods remain optional; the user's existing preferences are preserved.

Testing: 315 engine input tests, all three launcher regression suites and 60 independent launcher toggles/shortcut selectors passed. Native Settings passed 21 local source tests. All 12 new mods reached live gameplay at once, with zero VISE plugin initialization failures in the final runs and normal exit. KeepMyHUD, Time Control and Better Exhaust Flames menus opened independently; Retrace recorded and drew a route with five points on the native map; Ober Eats app and backpack/bag stream assets registered, Physique Levels found both protagonists, Better Preview loaded 10,147 pictures, No Man's Sea reported its boundary patch ready, and Native Settings installed. Gallery Exporter passed the synthetic JPEG test and all 15 copied game gallery pictures matched their exact embedded JPEG payloads. Fluid Smoke initialized with RR enabled; stock smoke fallback was confirmed configured for RR off. Full delivery/wardrobe changes, offshore driving, actual exhaust backfire and burnout rendering, all settings effects, physical controller and prolonged gameplay have not been exhaustively checked. Do not redistribute third-party game-derived content, local adaptations, or user data with the public release.

Legacy regression: VISE 0.7.1 loaded IDs 01, 37, 44, 47 and 48 with zero loader failures, reached gameplay at effective FSR 2x and exited normally. The final launcher suites and 60 switch/shortcut checks passed again.

## Extended local QA and controller correction

Two real gameplay sessions ran for approximately seven minutes and six minutes, including vehicle driving, burnout, normal game respawn, phone transactions and normal close, with all twelve fifth-page mods enabled and FSR 2x in gameplay. The longer session used DLSS Ray Reconstruction and the smoke log confirmed 123 of 123 smoke pictures (94 + 17 + 12), including actual tire slip; Better Exhaust Flames logged 15 burst events. Show Me The Logos replayed one district logo on entry; Retrace recorded movement and respawn. Time Control stopped the actual clock at 08:32 for the observation interval, then returned to game speed. The Ober Eats app deducted exactly $35 of test-save cash for its thermal backpack, generated six offers, accepted one, set the green route and successfully collected the order at La Madre Cafeteria. A temporary test-only warp was used to reach the shop; it was removed from the test session and never installed into the user's game. Full final doorstep handoff and payment, wardrobe/trunk preview interaction and offshore travel were not completed.

A virtual Xbox 360 controller connected through the host gamepad stack. Time Control and Better Exhaust Flames opened from configurable mod controller chords. The first HUD chord exposed a conflict with the engine camera's F7 handling and a repeated button edge; the correction guards modified F7 keys, latches each mod gesture until the physical chord fully releases, and delays the HUD menu action until the chord release. After recompiling, two controller HUD presses generated exactly two down/up pairs without camera toggles; the HUD menu opened and its own on/off toggle worked through the controller. All 317 engine input tests and the three launcher regression suites passed. A physical DualSense was enumerated by Windows, but there was no physical Xbox/XInput device at the time, so physical impulse-trigger motors cannot be certified from this test. Virtual input must not be represented as physical haptic validation.

## Sixth page - routes 61-72

Public VI 1.2.7.22 includes routes 61-72; 71 of 84 routes are automatically reproducible through its author-source installer. The VISE 1.2.2 play122 session is used; all new switches are off by default and their controller shortcuts are configurable.

| ID | Source | Action |
|---|---|---|
| 61 | [Tennis Anyone v0.1.1](https://github.com/JCdaLord/tennis-anyone/releases/tag/v0.1.1) | Court prompt or T |
| 62 | [Better Shopping v1.1.0](https://github.com/clock-worked/better-shopping/releases/tag/v1.1.0) | Owned clothing, shop progress and map checkmarks |
| 63 | [Pool Plus v3.0.0](https://github.com/jayem1427/pool-plus/releases) | B/R3 pool camera, 8/9-ball |
| 64 | [Street Names v0.8.2](https://github.com/DarthPotato/street-names/releases) | HUD reveal / D-pad down |
| 65 | [Skip Drive v0.10.4 beta](https://git.gtahub.st/Eman/skip-drive) | Partner driving, LT then Y; locally built from verified tag source |
| 66 | [TrueFastTravel v0.2.0](https://github.com/EraSoftware/TrueFastTravel/releases) | Native map travel point |
| 67 | [Immersive Shop Hours v0.4.2](https://github.com/MasterRoshiHehe/Immersive-Shop-Hours/releases) | Time-based shop access |
| 68 | [Animal Rescue VI](https://git.gtahub.st/gtracerr/Animal-Rescue-VI) | Animal prompts and clinic; tag source verified, runtime identifies v0.3.1 |
| 69 | [More Saved Outfits & Rename v1.2.0](https://github.com/Vausito/more-saved-outfits-and-rename/releases) | 20 slots by default, rename in wardrobe |
| 70 | [Immersive Hair Growth v0.3.4](https://github.com/MasterRoshiHehe/Immersive-Hair-Growth/releases) | Automatic clock-based growth |
| 71 | [Fish Basket v1.8.0](https://github.com/Patasnijak/fish-basket/releases/tag/v1.8.0) | J basket, O eat, native L1+D-pad combinations |
| 72 | [Serpent v1.0.1](https://github.com/grosskeks/Snake/releases/tag/1.0.1) | In-phone Snake game |

Fish Basket keyboard controls were locally remapped to J/O and the help page was updated; it is not combined with Ober Eats, Smart Trunk, GPS, Save Manager or Gyro Aim due to overlapping interaction/shortcut routes. Pool Plus B conflicts with Emotes. More Saved Outfits warns that lowering the slot count or disabling the plugin may discard extra outfits on the next save; back up your own save before changing this setting. Tennis, Fish Basket and Serpent external audio members were not staged. Skip Drive's tagged source build passed 19 upstream tests; Animal Rescue's exact tagged source was verified after the release CDN was unavailable. No third-party binaries/assets from these local builds are redistributed here.

Live QA: all twelve new mods plus Faster Startup and VISE Apps Folder loaded together (11 native plugins + three plain ASIs, zero initialization failures; one package plugin loaded). Actual gameplay reached FSR 2x and exited normally after approximately eight minutes. Tennis refused a too-small court, then a real court was reached using VISE's test-only waypoint warp: match started, Jason played Lucia, a controller serve produced an ace and score 15, and stopping restored clothing. Fish Basket opened from a virtual controller shortcut, created an actual cooler and generated shop orders. The in-phone Serpent game opened, moved, reached game over, restarted and returned to gameplay; Street Names rendered SR-25 on HUD reveal. TrueFastTravel created six map markers and reported available native confirmation; full fast travel confirmation was not exercised. Better Shopping calculated 88 stores and 21 map icons; More Saved Outfits installed 20 wardrobe rows for both characters and detected the rename patch; Shop Hours registered 908 locations; Animal Clinic registered two vet map markers; Hair Growth loaded 158 styles and detected Jason's initial style. Pool Plus verified five code checks; Skip Drive entered live script ticks. Complete pool matches, partner-drive skip, full fast travel, animal rescue, clothes renaming/purchases, elapsed hair growth, fishing and sale are not exhaustively tested. All 317 engine input tests, the three launcher regression suites and 72 switches/72 shortcut selectors passed. Tests used a copied save; the temporary tennis QA script was removed from the smoke session.


## Seventh page - routes 73-84

Public VI 1.2.7.22 adds routes 73-84 with VISE 1.2.2, configurable next-launch controller chords and default-off switches.

| ID | Source | Action |
|---|---|---|
| 73 | [Disc Golf v0.2.0](https://github.com/extralifemike/gta6-discgolf) | Phone store and scorecard; Num7 next disc, Num9 restart round; basket locally generated |
| 74 | [Surfnida v0.86 beta](https://github.com/xuzxultue/Surfnida) | F12 board/beach, Num4 menu, native controller controls; 42 locally generated wave and board assets |
| 75 | [Living Leonida 0.10.0](https://github.com/Finvarraz/Living-Leonida) | Crew phone app and companions |
| 76 | [Storm Chaser v1.1.0](https://github.com/ANobody-59/Storm-Chaser) | F6 HQ, F8 vehicle, F9 storm; Frame Generation Off; Twitch plugin omitted |
| 77 | [Flight Controls v1.0.0](https://github.com/sebastttt/FlightControls) | Aircraft PC controls |
| 78 | [Plate Changer v1.0.2](https://git.gtahub.st/AllTooSloppy/plate-changer) | Native workshop plate editing; source built with verified VISE 0.9.7 SDK |
| 79 | [Persistent Cars v1.1.0](https://github.com/affifuddin-hazam/persistent-cars) | Num0 car list; separate saved vehicle state |
| 80 | [CarSleep v0.2.0](https://github.com/eeoonf/ViceCarSleep) | Enter rear seat of parked owned car and choose wake-up time |
| 81 | [Sprint Indoors v1.0.0](https://gitlab.com/Derksniff/gta6-sprint-indoors-hotel-fast-travel) | Ctrl+F settings, J/K hotel prompts; built-in story mission guard; verified author archive, setup not run |
| 82 | [Wallpapers Expanded v1.1.0 tagged binary](https://git.gtahub.st/Nexomorph/wallpapers-expanded) | In-game phone app; scripts/phone-wallpapers; native log identifies 1.0.1 |
| 83 | [Maze Speedworks v1.4.1](https://github.com/rfg533/MazeSpeedworks) | Native Performance workshop upgrades; updater disabled |
| 84 | [Meritline v1.8.2](https://github.com/iamdopamine/Meritline) | Ctrl+Shift+F8; unmodified DLL loaded under .asi suffix; progress local |

Avoid combining Storm Chaser and Surfnida (shared weather), Storm Chaser and Variable Weather, or Storm Chaser with active frame generation. The launcher enforces documented selection conflicts and uses the existing offline VISE mode; other potentially conflicting garage, handling, and shared-key combinations are guarded. Surfnida's network update helper and optional Storm Chaser Twitch module are not installed; external audio members were omitted. The Disc Golf basket and 42 Surfnida wave/board assets are generated from the local game using source and output checks, not redistributed. No author binaries, user saves, copyrighted game assets, or private preferences from the local preview are included in this repository.

QA in copied saves: 317 engine input tests, three launcher regression suites, 84 UI toggles and 84 controller selectors passed. Two actual gameplay groups loaded with zero plugin initialization failures: Storm Chaser and ten other new mods with frame generation off, then Surfnida and the same ten other mods with native FSR 2x. Meritline showed 54 achievements with automatic recovery and actual unlock notification, Living Leonida's Andrea was called and joined the player, Disc Golf's $500 bag was purchased in-game, round started and the physical bag attached, Storm Chaser delivered a chase van and began and cancelled a hurricane, and Wallpapers Expanded applied a test PNG. Sprint Indoors and Persistent Cars menus opened; Persistent Cars' Num0 binding worked without F2 conflict, and Surfnida's Num4 was assigned and re-opened without changing HUD. Surf's introduction, teleport, all animation packs, board carrying, placement in water, mounting, paddling, sitting and dismounting worked; a full standing wave ride was not exercised. Flight Controls installed its hook, CarSleep passed native probes and initialized, Plate Changer initialized, Maze Speedworks populated 203+ records and 186 labels with no refusals and update check disabled. Full flight, car storage across save/reload, hotel fast travel, sleep recovery, vehicle plate purchase, workshop upgrade purchase, and a full disc-golf round are not exhaustive acceptance tests. The 1.2.7.22 public runtime uses the tested local code. Manual/local-preparation routes (04, 12, 13, 20, 21, 22, 55, 58, 65, 73, 74, 78, 81) are not automatically reproduced by its installer.


## VI mod downloads and offline packs

Use **Mods > Download / Offline Mods...** in VI-Settings (Python 3.11+ with Tkinter). The manager does not automatically enable mods, download omitted audio, or modify saves. 74 author downloads include the verified official Trainer 4.3.2, ViceUnleashed with ViceLua, and VI Emotes using selected non-audio byte ranges. Native trainer ZIP import accepts both tested 4.3.2 and legacy 4.1.0.

The remaining 10 routes (13, 21, 22, 55, 58, 65, 73, 74, 78, 81) require user-local prepared files. They can be exported from an existing verified installation and imported using a private offline ZIP, with every catalog member checked. ID 13 also exports the existing separate OpenSix overlay and checks local archive sizes and sample fingerprints; when importing to a new matching local game, only a new mods directory is created and its metadata timestamps adapted, never the original RPF archives. The offline package is not a public redistribution of game-derived material or third-party mod files.

Commands (from the VI directory, close the game first):
- Download supported: `py -3 VI-Install-Mods.py --ids all`
- Export missing local routes: `py -3 VI-Install-Mods.py --ids manual --export-pack "D:/VI-Offline.zip" --game-dir "D:/MyGame"`
- Combine downloads and offline routes: `py -3 VI-Install-Mods.py --ids all --from-pack "D:/VI-Offline.zip" --game-dir "D:/MyGame"`
- Offline-only restore from a private ZIP: `py -3 VI-Install-Mods.py --ids all --offline --from-pack "D:/VI-Offline.zip" --game-dir "D:/MyGame"`.

A private export of all routes also includes the original verified Trainer ZIP (use --trainer-archive if already downloaded). Existing custom files are never replaced; incompatible or corrupt pack members are rejected. Real Vehicles requires a matching game build and adequate free storage.

Verification: combined clean-install test reported all 84 routes verified, including 10 imported offline from a private pack with an empty cache and the new three direct routes. Independent private pack audit verified its full catalog and separate vehicle overlay payload. The fresh-overlay synthetic fixture confirmed timestamp rebasing without changing the base archive, and corrupted packs/unexpected paths were rejected before publishing. Native 4.3.2 ZIP importer, duplicate rejection, 84 switches/84 bindings, visible Mod Manager action and three native launcher regression suites passed. The actual mod manager window was observed launching.


## VI 96 optional mod routes (1.2.7.24)

All 12 routes below use the single-player VISE 1.2.2 runtime and have independent next-launch toggles and configurable controller bindings. Keep incompatible options in separate sessions; no game archive, save, copyrighted audio or generated studio asset is shipped publicly.

| ID | Version / upstream | Notes |
|---|---|---|
| 85 | [True Hulls 1.0.0](https://github.com/andizla/true-hulls/releases/tag/v1.0.0) | Num5 opens sliders; LB+D-pad Right stays native. Keep separate from overlapping handling/HUD bindings. |
| 86 | [Scooter Fam 0.1.0](https://github.com/ttolerantss/ScooterFam/releases/tag/v0.1.0) | Phone job app; stop the shift before story missions. |
| 87 | [Subtitles Plus 1.3.0](https://github.com/nemojinn/subtitles-plus/releases/tag/v1.3.0) | Dialogues, street and dispatch; game subtitle setting On; update checks disabled by default. |
| 88 | [Longer Burnout Smoke 1.2](https://github.com/Agnaren/longer-burnout-smoke/releases/tag/v1.2) | Native visuals; overlapping smoke mods are mutually exclusive. |
| 89 | [Jacket Over Armor 1.1.0](https://github.com/kAly-59/armor-over-jacket/releases/tag/v1.1.0) | Standalone DLL loaded as ASI; actual supported jacket/armor combination required. |
| 90 | [Unrestricted Camera](https://github.com/f0rreta/UnrestrictedCamera/releases/tag/release) | VISE Extensions page; limited camera scenarios, not general camera overhaul. |
| 91 | [Tee Time Golf 0.12.1](https://reworld.dev/mods/vadim_pavliukevich/tee-time?version=0.12.1) | Private offline route; original ZIP matches author's SHA. |
| 92 | [Yacht Life 0.8.0](https://reworld.dev/mods/vadim_pavliukevich/yacht-life?version=0.8.0) | Private offline route; original ZIP matches author's SHA. Ownership shared between saves in the same VISE profile. |
| 93 | [Immersive Waiting 0.1.1](https://vicemods.net/mods/immersive-waiting) | Experimental; hold B to enter supported standing/ground/railing rest, then hold Left or T. Wall-lean rest is not covered. |
| 94 | [Nosee Ink 0.3.10.3](https://github.com/NoseeMods/nosee-ink/releases/tag/v0.3.10.3) | Generates studio overrides locally from the user's own game. VI parks the generated stream when disabled and restores it on enable, retaining local tattoos. |
| 95 | [Running on Fumes 1.0.3](https://github.com/NaveeleaL/VItamins/releases/tag/running-on-fumes-v1.0.3) | E/H/Delete; refuel and waypoint prompts. Separate from Waiting. |
| 96 | [Pop The Trunk 1.0.0](https://github.com/NaveeleaL/VItamins/releases/tag/pop-the-trunk-v1.0.0) | G or D-pad Down at an open owned-car trunk; compatible refueling version 1.0.3. |

Downloads: **84 direct author-source routes and 12 private offline routes**. The previous 84-route offline pack still imports under this exact prefix with all member hashes checked. Tee Time and Yacht Life were retrieved from the author's LibertyCity uploads and verified against the published Reworld original ZIP hashes. Direct Reworld and mirror HTTP downloads timed out here, so these two use the verified local offline export rather than advertising a broken direct route. A new combined private pack can be exported with `--ids manual`.

Validation: 317 engine input tests passed (2 ignored), 96 launcher switches and 96 bindings, 3 native launcher regression suites, all 12 new install routes and previous-pack catalog compatibility. Both actual game test groups reached world and exited normally without plugin/script initialization errors. True Hulls Num5 sliders changed 15% to 20%, its splash plugin patched 15 bow/9 propeller/27 foam records; Scooter Fam opened, started a job with helmet/marker and went off duty normally; Subtitles Plus loaded its database and displayed ambient radio subtitle events with online checks off; burnout smoke patched 4 smoke and 47 dust effects; Jacket Over Armor hooked and tracked both players, Unrestricted Camera and yacht wardrobe initialized. Tee Time booked a virtual $100 round and delivered a cart nearby; Yacht Life model selection and insufficient-funds handling passed. Waiting advanced the clock 08:58 to 14:59 (361/360 minutes). Nosee Ink generated two studios and 2,393 designs, displayed its phone app and marked a studio; all 22 generated stream files survived disable/re-enable byte-identically. Running on Fumes cycled marina, airport and gas station waypoints; Pop The Trunk loaded and correctly detected no open owned trunk. A complete golf round, actual yacht purchase/sleep, tattoo application, armor equip cycle, camera-specific scenario, actual refueling and can storage were not exercised in these runs. Tested with copied saves only; do not infer universal compatibility across all 96 simultaneous options.


## VI 108 optional mod routes (1.2.7.25)

All 12 new routes use single-player VISE 1.2.2, independent next-launch toggles and configurable controller bindings. No game archives, saves, copyrighted audio or third-party mod binaries are publicly packaged.

| ID | Version / official source | Notes |
|---|---|---|
| 97 | [Wait Your Turn 1.2.0](https://github.com/dydrmr/WaitYourTurn/releases/download/v1.2.0/WaitYourTurn.1.2.0.zip) | Traffic yielding; native plugin. |
| 98 | [Hitch Your Stash 1.0.0](https://github.com/NaveeleaL/VItamins/releases/download/hitch-your-stash-v1.0.0/Hitch_Your_Stash_1.0.0.zip) | Trailer storage; keep separate from other trunk mods. |
| 99 | [Merge Da Bags 1.1.0](https://github.com/NaveeleaL/VItamins/releases/download/merge-da-bags-v1.1.0/Merge_Da_Bags_1.1.0.zip) | Num2 merges nearby stash bags. Only the VISE build is used. |
| 100 | [EatMe 1.1.0](https://github.com/Vausito/eatme/releases/download/v1.1.0/EatMe-1.1.0.zip) | Food stores and phone app; keep separate from Ober Eats and Rydeme. |
| 101 | [Mobile Mechanic 0.1.0](https://libertycity.net/files/gta-6/250016-mobile-mechanic.html) | Private offline route; call interface and text remain, optional audio omitted. |
| 102 | [Better Car Selling 1.4.3](https://github.com/p0nx77/better-car-selling/tree/84225a98559677a4183a5e84c19e7984c72c6075) | Private offline route; compiled exact author source commit, separate INI options. |
| 103 | [Unlock Doors 1.0.0](https://github.com/JamesCicada/unlock-doors/releases/download/v1.0.0/unlock-doors-1.0.0.zip) | E/Y native door interaction; diagnostics moved to Num3. |
| 104 | [Clerk Shop 0.7.3](https://github.com/majiclama97531-creator/clerk-shop/releases/download/v0.7.3/Clerk-Shop-0.7.3.zip) | Clerk and rack shopping; keep separate from overlapping shopping overlays. |
| 105 | [Rydeme DRIVER 1.2.0](https://github.com/kekelxd/rydeme-driver/releases/download/v1.2.0/rydeme-driver-1.2.0.zip) | Drive jobs through the phone; F5/F6 offers. Separate from EatMe, Storm Chaser and Mission Replay. |
| 106 | [Photo Studio Plus 0.4.49](https://git.gtahub.st/durg/Photo-Studio-PLUS/releases/download/v0.4.49/PhotoStudioPlus-v0.4.49.zip) | Private offline route; built exact author source tag with verified VISE SDK. Separate from other camera and photo plugins. |
| 107 | [Hat Mask & Glasses 1.3.1](https://github.com/Yuskay0/Wear-Hat-Mask-Glasses-Together-GTA-VI/releases/download/v1.3.1/WearHatMaskGlassesTogether_GTA6_v1.3.1.zip) | Wear compatible hat, mask and glasses together. |
| 108 | [SKYPORT 1.0](https://github.com/XTBK/skyport-planes-and-hangars/tree/46fd6c1f51e2f7ed212a70e815b4f12cf88b1d5d) | Phone app, hangars and aircraft; pinned source files with individual hashes. |

Downloads: **93 direct author-source routes and 15 private offline routes**. Prior .23 and .24 offline packs remain compatible with the catalog prefix and checked member hashes. Mobile Mechanic was retrieved from the author mirror, matching the original SHA; Better Car Selling and Photo Studio Plus were compiled from verified author source. The new private offline export covers 101,102,106 and core dependencies.

Validation: 317 engine input tests passed (2 ignored), three launcher regression suites, 108 launcher switches and 108 controller bindings, all 12 new install routes and previous offline catalog compatibility. 14 Photo Studio source tests and Better Car Selling's offline plugin/lifecycle tests passed. Both copied-save actual game runs reached the world with zero failed plugin loads and exited normally. Wait Your Turn was loaded as a plain ASI; Hitch Your Stash loaded and correctly detected no nearby trailer; Merge Da Bags Num2 reported no mergeable bags, and Unlock Doors Num3 made its diagnostic report. Better Car Selling installed its in-game hooks. Hat Mask & Glasses patched 503 conflicts across 42 head categories. Rydeme opened and correctly required a vehicle before going online; Mobile Mechanic registered its contact, received a call and correctly requested a vehicle (optional voice/ring omitted); SKYPORT displayed 17 aircraft and four hangars, and bought the $4,000 in-game Kelly County hangar. EatMe ordered a virtual $25 sandwich, cooked it and spawned a courier with a map marker; Clerk Shop loaded 168 rack records and its backup key correctly reported no nearby apparel rack. Photo Studio PLUS installed the pause menu entry and opened the native photo mode, added six overlay settings and switched to the Studio camera. Full traffic-yield behavior, trailer storage, actual bag merge, locked-door opening, completed sale/ride/food delivery/repair, clothing purchase or outfit equip, aircraft purchase, and still-photo export were not exercised; no claim of universal simultaneous compatibility. Tests ran on copied saves only.


## VI 120 optional mod routes (1.2.7.26)

Twelve new mods use the single-player VISE 1.2.2 runtime and independent next-launch toggles, with configurable controller bindings. No game archives, saves, copyrighted audio or third-party mod binaries are publicly packaged.

| ID | Version / official source | Notes |
|---|---|---|
| 109 | [Brian's Boatworks & Marina 2.1.0](https://github.com/sjackp/brians-boatworks-marina/releases/download/v2.1.0/Brians-Boatworks-and-Marina-v2.1.0.zip) | Native ASI loading through VISE, exact DLL bytes. Register boats at marina lifts; phone My Boats. Avoid other boat/garage registration mods. |
| 110 | [Lively NPCs VISE 1.6.0](https://github.com/mirrox1337/lively-npcs/releases/download/vise-v1.6.0/lively-npcs-vise-1.6.0.zip) | Experimental VISE script; adapts traffic and NPC behavior. Keep separate from overlapping NPC behavior mods. |
| 111 | [Nearby Secrets 1.1.0](https://github.com/utachiwana/gta6-nearby-secrets/releases/download/v1.1.0/nearby-secrets-v1.1.0.zip) | Lookout phone contact and nearby secret hints; separate from Collectibles. |
| 112 | [Side Mission Markers 1.0.0](https://github.com/Peron4TheWin/SideMissionMarkers/releases/download/v1.0.0/SideMissionMarkers.zip) | Native map markers and per-mission descriptions, through VISE ViceHook compatibility. |
| 113 | [Glass Car Screen 0.30.0](https://github.com/VantageXV/glass-car-screen/releases/download/v0.30.0/glass-car-screen-0.30.0-VISE.zip) | F7 or LB+RB; dashboard in Dubsta, Animus, Schafter S or Paragon. Includes the author helper and local telemetry UI. Optional sound/radio/on-demand disabled by default; no web streaming or sign-in tested. |
| 114 | [DriveView 3.1.0](https://github.com/netscaper-74/DriveView/releases/download/v3.1.0/DriveView-3.1.0.zip) | Num6 menu, enabled when selected; use default launcher FOV and separate from other camera mods. |
| 115 | [Persistent Makeup 1.0.0](https://github.com/Vausito/persistent-makeup/releases/download/v1.0.0/Persistent-Makeup-1.0.0.zip) | Keeps Lucia makeup after washing and sleeping. |
| 116 | [Purchasable & Wearable Gloves 1.0](https://github.com/Clairikus/Purchasable-And-Wearable-Gloves-Mod/releases/download/v1.0/PurchasableWearableGloves-v1.0.zip) | Clothing counter and wardrobe gloves; separate from overlapping shop mods. |
| 117 | [Mirror Styles 1.0.3](https://github.com/Vausito/mirror-styles/releases/download/v1.0.3/Mirror-Styles-1.0.3.zip) | Previously bought hairstyles, beard and makeup from safehouse mirror. |
| 118 | [Hair Control 1.1.0](https://github.com/Vausito/hair-control/releases/download/v1.1.0/Hair-Control-1.1.0.zip) | Num8 instead of L, plus native Outfits wheel. Compatible styles only. |
| 119 | [AFK Screen 1.0.2](https://github.com/davehornik/gtaVI-mods/releases/download/afk-screen-v1.0.2/AFK-Screen-1.0.2.zip) | Idle stats display, game continues running. Uses the included free fonts; proprietary optional fonts omitted. |
| 120 | [No Star Glare 1.0](https://github.com/FeelFried/No-star-glare-GTA6/releases/download/1.0/no_star_glare.luau) | Ctrl+L cycles flares, coronas, bloom and stock mode. |

Downloads: **105 direct author-source routes and 15 private offline routes**. All twelve new routes use official archives or individual verified files; `.23`, `.24` and `.25` private packs are compatible with the exact catalog prefix and checked member hashes.

Validation: 317 engine input tests passed (2 ignored), all three launcher regression suites, 120 launcher switches and bindings, all 12 direct install routes, and compatibility of the three earlier private pack manifests. Two final actual game sessions on copied saves reached world and exited normally, with zero failed plug-in loads. Brian's Marina loaded its plain ASI using unchanged DLL bytes, built seven screens from thirteen stock entries, registered its phone app and displayed My Boats with the expected no-owned-boats state. Lively NPCs ran and reported live pedestrian/vehicle statistics. Nearby Secrets registered Lookout and sent two messages; Side Mission Markers added 28/57 applicable markers and displayed the map. DriveView opened with Num6 and changed the camera preset from Normal to Strong. No Star Glare changed flares and coronas to zero. AFK Screen displayed the free-font overlay at idle and dismissed it on input. Persistent Makeup reported its active hook; Wearable Gloves loaded 125 gloves and 63 stores and detected native wardrobe APIs; Mirror Styles made 28 purchased styles free at the mirror and patched the hair script. Hair Control Num8 correctly refused an unsupported Jason hairstyle. Glass Car Screen matched the Dubsta screen texture, launched its exact author helper, delivered frames, displayed the actual local dashboard with F7, and handled a Right input (no online playback, sign-in or external media tested). Initial QA revealed the helper could hold the runner log pipes open after game exit; VI now closes only the exact helper and its browser descendants owned by the exited game and bounds pipe draining. Independent regression proved runner exit and cleanup while an identical unrelated helper remained untouched; actual retest logged helper closure and VI exit 0, with no QA game/helper processes remaining. Full boat registration/purchase, full NPC behavior, actual driving camera behavior, specific marker/secret completion, makeup wash/sleep, glove purchase/equip, mirror visit and a compatible hair tie cycle were not exercised. No claim of universal simultaneous compatibility. All gameplay tests used copies of the original saves.
