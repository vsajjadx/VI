# VI optional single-player mods

Use Mods in VI Settings to switch each mod on or off, assign a chord or choose Off. Save applies changes on the next launch. Controls > Shortcuts includes the F1 menu, which defaults to L2 + Create. On Xbox, View and Menu correspond to Create and Options.

The four next-launch shortcuts write a pending preference. Other actions require the mod to be enabled. All off includes the trainer. The trainer tab shares the same preference.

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

Driving Overhaul, Friendzone and VItals share F11. Choose at most one. ViceUnleashed conflicts with both Driving Overhaul and Tenet. The launcher rejects conflicting combinations before starting.

The immersion selection includes Fair Cops, World Seating, Partner Hurry, Motel Sleep and Snappy Menus. Friendzone uses its local plug-in and requires a second controller for two players.

The local library is separate from the engine build. Keep bin/VI-Mods/catalog.txt and bin/VI-Mods/library together, including notices. The launcher checks the catalog SHA-256 and stages the selected files plus VISE 1.2.2 into bin/VI-Mods/play. Both preparation and play use that path. The trainer uses bin/mods and bin/menyooStuff. Keep the original game and save files outside the library.
