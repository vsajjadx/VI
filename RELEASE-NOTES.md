# VI 1.2.7.19 for Windows x64

## FPS and F1 settings

- The compact FPS counter sits at the top center, flush with the upper edge. It shows one measured value. With frame generation active it uses the output count, including generated frames. A dash means the count is unavailable. Advanced and developer views remain optional.
- In F1, choose a frame generator and a supported multiplier, then apply the changes. Restart VI after changing generators. Lemon supports 2× through 6× in SDR. FSR supports 2×. DLSS and XeSS availability depends on hardware and installed libraries.
- The portable F1 menu writes compatible settings to the native settings file. It omits unavailable entries, including keyboard driving, vehicle auto-centering, tree quality overrides and population density controls on this build.

## Rendering fixes

- VI now looks for custom shaders only in the active engine's own folder during first run, precompilation and play. Old files in “bin/shader-replace” could corrupt the lower half of the picture. You can leave that folder in place.
- To reduce flashes under moving cars at night, VI uses Low for ray-traced local shadows when a profile inherits High or Low without an explicit engine preference. This can reduce local shadow detail. Dynamic shadows, regular local shadow quality and frame generation retain their own settings.
- To change this preference, open VI-Settings.exe and select Rt Local Shadows under Shadows & ray tracing in the engine settings. Existing explicit engine choices are preserved.

## Installation

Download **VI-1.2.7.19-Windows-x64.zip** and extract the VI folder. Back up saves and settings before upgrading. Keep your working cache-vi folder. Open VI-Settings.exe and select your own game folder. On a fresh installation, run VI-First-Run.cmd once, wait for the world to load and exit normally. Use GTA-VI.exe for regular play.

The archive excludes the game, saves, personal settings, GPU caches and optional trainer.

## Verification

On game build 1.0.2.1 the damaged image cleared after excluding legacy shaders. Two night traffic samples with the same save and FSR 2× showed no severe under-car flashes with the Low setting. Other scenes and lighting conditions may differ.

[Source and build instructions](https://github.com/vsajjadx/VI/tree/v1.2.7.19/sources/1.2.7.19) · [Executable hashes](https://github.com/vsajjadx/VI/blob/v1.2.7.19/SOURCE-IDENTITY.json)
